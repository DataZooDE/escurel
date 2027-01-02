package io.escurel.desktop

import java.util.Locale

data class AudioPermissionDecision(
  val allowed: Boolean,
  val grantedResources: List<String>,
  val rejectReason: String? = null,
)

/**
 * Pure, JVM-testable policy for WebView `onPermissionRequest` audio capture grants (P1-5).
 *
 * Security invariants:
 * - Only trusts the local Tauri WebView origin (`http://tauri.localhost`, `https://tauri.localhost`,
 *   or `tauri://localhost`); rejects all external, subdomain, port-shifted, or malformed origins.
 * - Filters requested resources strictly to `android.webkit.resource.AUDIO_CAPTURE`, never
 *   auto-granting camera, protected media ID, or MIDI SysEx.
 */
object WebViewAudioPermissionPolicy {
  const val RESOURCE_AUDIO_CAPTURE: String = "android.webkit.resource.AUDIO_CAPTURE"

  private val ALLOWED_ORIGINS: Set<Pair<String, String>> = setOf(
    "http" to "tauri.localhost",
    "https" to "tauri.localhost",
    "tauri" to "localhost",
  )

  fun isTrustedLocalOrigin(rawOrigin: String?): Boolean {
    if (rawOrigin.isNullOrBlank()) return false
    val trimmed = rawOrigin.trim()
    if (trimmed.any { it.isWhitespace() || it.isISOControl() }) return false

    val schemeSep = trimmed.indexOf("://")
    if (schemeSep <= 0) return false
    val scheme = trimmed.substring(0, schemeSep).lowercase(Locale.ROOT)
    val rest = trimmed.substring(schemeSep + 3)

    if (rest.contains('?') || rest.contains('#')) return false

    val slashIdx = rest.indexOf('/')
    val authority = if (slashIdx >= 0) rest.substring(0, slashIdx) else rest
    val path = if (slashIdx >= 0) rest.substring(slashIdx) else ""

    if (path.isNotEmpty() && path != "/") return false
    if (authority.isEmpty() || authority.contains('@') || authority.contains(':')) return false

    val host = authority.lowercase(Locale.ROOT)
    return (scheme to host) in ALLOWED_ORIGINS
  }

  fun filterAudioResources(requestedResources: Array<out String>?): List<String> {
    if (requestedResources == null || requestedResources.isEmpty()) return emptyList()
    return if (requestedResources.any { it == RESOURCE_AUDIO_CAPTURE }) {
      listOf(RESOURCE_AUDIO_CAPTURE)
    } else {
      emptyList()
    }
  }

  fun evaluate(rawOrigin: String?, requestedResources: Array<out String>?): AudioPermissionDecision {
    if (!isTrustedLocalOrigin(rawOrigin)) {
      return AudioPermissionDecision(
        allowed = false,
        grantedResources = emptyList(),
        rejectReason = "untrusted_origin",
      )
    }
    val filtered = filterAudioResources(requestedResources)
    if (filtered.isEmpty()) {
      return AudioPermissionDecision(
        allowed = false,
        grantedResources = emptyList(),
        rejectReason = "no_allowed_resources",
      )
    }
    return AudioPermissionDecision(
      allowed = true,
      grantedResources = filtered,
      rejectReason = null,
    )
  }

  fun isPermissionGranted(
    permissions: Array<out String>,
    grantResults: IntArray,
    targetPermission: String,
    grantedValue: Int = 0,
  ): Boolean {
    val count = minOf(permissions.size, grantResults.size)
    for (i in 0 until count) {
      if (permissions[i] == targetPermission) {
        return grantResults[i] == grantedValue
      }
    }
    return false
  }
}
