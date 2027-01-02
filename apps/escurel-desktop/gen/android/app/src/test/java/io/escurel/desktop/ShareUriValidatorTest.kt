package io.escurel.desktop

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ShareUriValidatorTest {
  private val ownPkg = "io.escurel.desktop"

  @Test
  fun rejectsFileSchemeExfiltratingDeviceKey() {
    val result = ShareUriValidator.validateUriString(
      "file:///data/user/0/io.escurel.desktop/files/device.key",
      ownPkg,
    )
    assertFalse("file:// device.key must be rejected", result.allowed)
    assertEquals("unsupported_scheme", result.reasonCode)
  }

  @Test
  fun rejectsAllFileSchemeUrisIncludingPublicStorage() {
    val candidates = listOf(
      "file:///sdcard/Download/report.pdf",
      "FILE:///data/user/0/io.escurel.desktop/files/oauth-personal.json",
      "file:///data/data/io.escurel.desktop/files/read-cache.key",
      "file://localhost/etc/hosts",
    )
    for (uri in candidates) {
      val result = ShareUriValidator.validateUriString(uri, ownPkg)
      assertFalse("Expected rejection for $uri", result.allowed)
      assertEquals("unsupported_scheme", result.reasonCode)
    }
  }

  @Test
  fun rejectsOtherNonContentSchemes() {
    val candidates = listOf(
      "http://example.com/file.pdf",
      "https://example.com/file.pdf",
      "android.resource://io.escurel.desktop/raw/secret",
      "javascript:alert(1)",
      "data:text/plain;base64,SGVsbG8=",
      "",
      "   ",
    )
    for (uri in candidates) {
      val result = ShareUriValidator.validateUriString(uri, ownPkg)
      assertFalse("Expected rejection for $uri", result.allowed)
    }
  }

  @Test
  fun rejectsOwnPackageAndFileProviderAuthorities() {
    val candidates = listOf(
      "content://io.escurel.desktop.fileprovider/my_images/secret.bin",
      "content://io.escurel.desktop.fileprovider/my_cache_images/temp.jpg",
      "content://io.escurel.desktop/files/device.key",
      "content://IO.ESCUREL.DESKTOP.FileProvider/files/device.key",
      "content://0@io.escurel.desktop.fileprovider/files/device.key",
      "content://10@io.escurel.desktop/files/oauth-gw.json",
      "content://io.escurel.desktop.custom.provider/any",
      "content://io.escurel.desktop%2efileprovider/files/device.key",
    )
    for (uri in candidates) {
      val result = ShareUriValidator.validateUriString(uri, ownPkg)
      assertFalse("Own package/FileProvider URI must be rejected: $uri", result.allowed)
      assertEquals("own_package_authority", result.reasonCode)
    }
  }

  @Test
  fun rejectsContentUrisTargetingAppPrivatePathsOrTraversal() {
    val candidates = listOf(
      "content://com.thirdparty.provider/data/user/0/io.escurel.desktop/files/device.key",
      "content://com.thirdparty.provider/data/user_de/0/io.escurel.desktop/files/token.txt",
      "content://com.thirdparty.provider/data/data/io.escurel.desktop/files/read-cache.key",
      "content://com.thirdparty.provider/storage/emulated/0/Android/data/io.escurel.desktop/files/secret.bin",
      "content://com.android.providers.downloads.documents/document/raw%3A%2Fdata%2Fuser%2F0%2Fio.escurel.desktop%2Ffiles%2Fdevice.key",
      "content://com.android.providers.downloads.documents/document/raw%253A%252Fdata%252Fdata%252Fio.escurel.desktop%252Ffiles%252Fdevice.key",
      "content://com.thirdparty.provider/files?path=%2Fdata%2Fuser%2F0%2Fio.escurel.desktop%2Ffiles%2Foauth.json",
      "content://com.thirdparty.provider/../../data/user/0/io.escurel.desktop/files/device.key",
      "content://com.thirdparty.provider/proc/self/fd/5",
      "content:///data/user/0/io.escurel.desktop/files/device.key",
    )
    for (uri in candidates) {
      val result = ShareUriValidator.validateUriString(uri, ownPkg)
      assertFalse("App-private/traversal content URI must be rejected: $uri", result.allowed)
    }
  }

  @Test
  fun rejectsContentUriMatchingExplicitAppPrivateDirs() {
    val result = ShareUriValidator.validateUriString(
      "content://com.thirdparty.provider/custom/sandbox/app_files/device.key",
      ownPkg,
      appPrivateDirs = listOf("/custom/sandbox/app_files"),
    )
    assertFalse("Explicit app-private dir match must be rejected", result.allowed)
    assertEquals("app_private_path", result.reasonCode)
  }

  @Test
  fun acceptsValidExternalContentUris() {
    val valid = listOf(
      "content://media/external/images/media/42",
      "content://media/external/audio/media/99",
      "content://media/external/file/1024",
      "content://com.google.android.apps.docs.storage/document/acc%3D1%3Bdoc%3D12345",
      "content://com.android.providers.downloads.documents/document/raw%3A%2Fstorage%2Femulated%2F0%2FDownload%2Freport.pdf",
      "content://com.android.externalstorage.documents/document/primary%3ADocuments%2Fmeeting-notes.md",
      "content://com.whatsapp.provider.media/item/abc-123.pdf",
      "content://com.example.fileprovider/shared/io.escurel.desktop-guide.pdf",
      "content://com.example.fileprovider/shared/report..final.pdf",
      "content://io.escurel.desktop2/shared/document.pdf",
    )
    for (uri in valid) {
      val result = ShareUriValidator.validateUriString(uri, ownPkg)
      assertTrue("Expected valid external content URI to be allowed: $uri (got ${result.reasonCode})", result.allowed)
    }
  }
}
