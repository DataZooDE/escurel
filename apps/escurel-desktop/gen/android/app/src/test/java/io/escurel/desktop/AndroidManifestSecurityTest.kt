package io.escurel.desktop

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class AndroidManifestSecurityTest {
  private fun readManifest(): String {
    val candidates = listOf(
      File("src/main/AndroidManifest.xml"),
      File("app/src/main/AndroidManifest.xml"),
    )
    val manifest = candidates.firstOrNull { it.isFile }
      ?: error("Could not locate AndroidManifest.xml from ${File(".").absolutePath}")
    return manifest.readText()
  }

  @Test
  fun manifestDoesNotExportFileSchemeActionView() {
    val xml = readManifest()
    assertFalse(
      "AndroidManifest.xml must NOT declare android:scheme=\"file\" (P1-2 secret exfiltration risk)",
      xml.contains("android:scheme=\"file\""),
    )
    assertTrue(
      "AndroidManifest.xml must keep content:// ACTION_VIEW support",
      xml.contains("android:scheme=\"content\""),
    )
  }

  @Test
  fun manifestDeclaresRecordAudioAndOptionalMicrophoneFeature() {
    val xml = readManifest()
    assertTrue(
      "AndroidManifest.xml must declare RECORD_AUDIO permission for Voice Note capture (P1-5)",
      xml.contains("android:name=\"android.permission.RECORD_AUDIO\""),
    )
    assertTrue(
      "AndroidManifest.xml must mark microphone hardware as optional so tablets remain eligible",
      xml.contains("android:name=\"android.hardware.microphone\"") &&
        xml.contains("android:required=\"false\""),
    )
  }
}
