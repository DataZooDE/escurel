package io.escurel.desktop

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WebViewAudioPermissionPolicyTest {
  private val audio = WebViewAudioPermissionPolicy.RESOURCE_AUDIO_CAPTURE
  private val video = "android.webkit.resource.VIDEO_CAPTURE"
  private val protectedMedia = "android.webkit.resource.PROTECTED_MEDIA_ID"
  private val midi = "android.webkit.resource.MIDI_SYSEX"

  @Test
  fun allowsTrustedLocalTauriOriginsForAudioCapture() {
    val trusted = listOf(
      "http://tauri.localhost",
      "http://tauri.localhost/",
      "https://tauri.localhost",
      "https://tauri.localhost/",
      "tauri://localhost",
      "tauri://localhost/",
      "HTTPS://TAURI.LOCALHOST/",
    )
    for (origin in trusted) {
      val decision = WebViewAudioPermissionPolicy.evaluate(origin, arrayOf(audio))
      assertTrue("Expected trusted origin to be allowed: $origin", decision.allowed)
      assertEquals(listOf(audio), decision.grantedResources)
    }
  }

  @Test
  fun rejectsUntrustedOrMalformedOrigins() {
    val untrusted = listOf(
      null,
      "",
      "   ",
      "https://evil.example",
      "https://gateway.escurel.io",
      "http://tauri.localhost.evil.com",
      "https://sub.tauri.localhost",
      "http://tauri.localhost:8080",
      "https://tauri.localhost:8443/",
      "http://user@tauri.localhost",
      "http://tauri.localhost/some/path",
      "http://tauri.localhost/?q=1",
      "http://tauri.localhost/#frag",
      "file:///",
      "about:blank",
      "tauri://evilhost",
      "javascript:alert(1)",
    )
    for (origin in untrusted) {
      val decision = WebViewAudioPermissionPolicy.evaluate(origin, arrayOf(audio))
      assertFalse("Untrusted origin must be rejected: $origin", decision.allowed)
      assertTrue(decision.grantedResources.isEmpty())
      assertEquals("untrusted_origin", decision.rejectReason)
    }
  }

  @Test
  fun filtersOnlyAudioCaptureAndNeverAutoGrantsCameraOrProtectedMedia() {
    val mixed = WebViewAudioPermissionPolicy.evaluate(
      "http://tauri.localhost/",
      arrayOf(video, audio, protectedMedia, midi),
    )
    assertTrue("Audio capture should be allowed from mixed request", mixed.allowed)
    assertEquals(
      "Must grant ONLY RESOURCE_AUDIO_CAPTURE, never camera/protected media/midi",
      listOf(audio),
      mixed.grantedResources,
    )

    val nonAudioRequests = listOf(
      emptyArray(),
      arrayOf(video),
      arrayOf(protectedMedia),
      arrayOf(midi),
      arrayOf(video, protectedMedia),
    )
    for (resources in nonAudioRequests) {
      val decision = WebViewAudioPermissionPolicy.evaluate("http://tauri.localhost/", resources)
      assertFalse("Non-audio resource request must be denied", decision.allowed)
      assertTrue(decision.grantedResources.isEmpty())
      assertEquals("no_allowed_resources", decision.rejectReason)
    }
  }

  @Test
  fun evaluatesRuntimePermissionGrantResultsSafely() {
    val recAudio = "android.permission.RECORD_AUDIO"
    assertTrue(
      WebViewAudioPermissionPolicy.isPermissionGranted(
        arrayOf(recAudio),
        intArrayOf(0),
        recAudio,
      ),
    )
    assertFalse(
      WebViewAudioPermissionPolicy.isPermissionGranted(
        arrayOf(recAudio),
        intArrayOf(-1),
        recAudio,
      ),
    )
    assertFalse(
      "Empty grant results (interrupted dialog) must fail closed",
      WebViewAudioPermissionPolicy.isPermissionGranted(
        emptyArray(),
        intArrayOf(),
        recAudio,
      ),
    )
    assertFalse(
      "Mismatched array lengths must fail closed without throwing",
      WebViewAudioPermissionPolicy.isPermissionGranted(
        arrayOf(recAudio),
        intArrayOf(),
        recAudio,
      ),
    )
    assertFalse(
      "Unrelated granted permission must not satisfy RECORD_AUDIO",
      WebViewAudioPermissionPolicy.isPermissionGranted(
        arrayOf("android.permission.CAMERA"),
        intArrayOf(0),
        recAudio,
      ),
    )
  }
}
