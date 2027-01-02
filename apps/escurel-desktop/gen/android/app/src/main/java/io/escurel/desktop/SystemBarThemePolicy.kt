package io.escurel.desktop

import java.util.Locale

data class SystemBarAppearance(
  val isDark: Boolean,
  val isAppearanceLightStatusBars: Boolean,
  val isAppearanceLightNavigationBars: Boolean,
  val rootBackgroundHex: String,
)

/**
 * Pure, JVM-testable policy for the JS→Kotlin `EscurelSystemUi` theme bridge (P2-20).
 *
 * Security invariants:
 * - Only accepts calls when the WebView is currently loaded on a trusted local Tauri origin
 *   (`http://tauri.localhost`, `https://tauri.localhost`, or `tauri://localhost`); rejects
 *   all external, subdomain, port-shifted, `file://`, `javascript:`, or malformed URLs.
 * - Maps `isDark` cleanly to `WindowInsetsControllerCompat` light-bar icon polarity and
 *   matching Escurel canvas root background colors (`#0F172A` dark / `#FFFFFF` light).
 */
object SystemBarThemePolicy {
  const val BRIDGE_NAME: String = "EscurelSystemUi"
  const val DARK_ROOT_BG_HEX: String = "#0F172A"
  const val LIGHT_ROOT_BG_HEX: String = "#FFFFFF"

  private val TRUSTED_ORIGINS: Set<Pair<String, String>> = setOf(
    "http" to "tauri.localhost",
    "https" to "tauri.localhost",
    "tauri" to "localhost",
  )

  fun computeAppearance(isDark: Boolean): SystemBarAppearance {
    return SystemBarAppearance(
      isDark = isDark,
      isAppearanceLightStatusBars = !isDark,
      isAppearanceLightNavigationBars = !isDark,
      rootBackgroundHex = if (isDark) DARK_ROOT_BG_HEX else LIGHT_ROOT_BG_HEX,
    )
  }

  fun resolveEffectiveDark(overrideDark: Boolean?, systemNightMode: Boolean): Boolean {
    return overrideDark ?: systemNightMode
  }

  fun isTrustedWebViewUrl(rawUrl: String?): Boolean {
    if (rawUrl.isNullOrBlank()) return false
    if (rawUrl.any { it.isISOControl() }) return false
    val trimmed = rawUrl.trim()
    if (trimmed.any { it.isWhitespace() }) return false

    val schemeSep = trimmed.indexOf("://")
    if (schemeSep <= 0) return false
    val scheme = trimmed.substring(0, schemeSep).lowercase(Locale.ROOT)
    val rest = trimmed.substring(schemeSep + 3)

    val authorityEnd = rest.indexOfAny(charArrayOf('/', '?', '#'))
    val authority = if (authorityEnd >= 0) rest.substring(0, authorityEnd) else rest
    if (authority.isEmpty() || authority.contains('@') || authority.contains(':')) return false

    val host = authority.lowercase(Locale.ROOT)
    return (scheme to host) in TRUSTED_ORIGINS
  }
}
