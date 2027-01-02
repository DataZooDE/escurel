package io.escurel.desktop

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.File
import java.nio.file.Files

class ShareIntentSizeLimitTest {
  @Test
  fun maxShareBytesMatchesUnified11MiBCap() {
    assertEquals(11L * 1024L * 1024L, ShareIntentHandler.MAX_SHARE_BYTES)
  }

  @Test
  fun formatsPlainEnglishMbMessageWithoutRawBytes() {
    val fourteenPointTwoMb = (14.2 * 1024 * 1024).toLong()
    val msg = ShareIntentHandler.formatFileTooLargeError(fourteenPointTwoMb)
    assertEquals("File is too large (14.2 MB). Maximum size is 11 MB.", msg)
    assertFalse("Must not leak raw byte cap", msg.contains("11534336"))
    assertFalse("Must not reference legacy 50 MiB cap", msg.contains("50"))

    val unknownSizeMsg = ShareIntentHandler.formatFileTooLargeError(null)
    assertEquals("File is too large. Maximum size is 11 MB.", unknownSizeMsg)
  }

  @Test
  fun checkPreStageFileSizeRejectsOversizedBeforeOpeningStream() {
    val cap = ShareIntentHandler.MAX_SHARE_BYTES
    assertNull("Exact 11 MiB must be accepted", ShareIntentHandler.checkPreStageFileSize(cap))
    assertNull("Unknown size (-1) falls through to streaming cap", ShareIntentHandler.checkPreStageFileSize(-1L))
    assertNull("Null size falls through to streaming cap", ShareIntentHandler.checkPreStageFileSize(null))

    val over = (14.2 * 1024 * 1024).toLong()
    val err = ShareIntentHandler.checkPreStageFileSize(over)
    assertEquals("File is too large (14.2 MB). Maximum size is 11 MB.", err)
  }

  @Test
  fun stageStreamBoundedAcceptsAtCapAndRejectsOneByteOverWithoutLeavingPartialFile() {
    val tmpDir = Files.createTempDirectory("escurel-share-limit-test").toFile()
    try {
      val smallCap = 1024L
      val okResult = ShareIntentHandler.stageStreamBounded(
        filesDir = tmpDir,
        stream = ByteArrayInputStream(ByteArray(smallCap.toInt()) { 0x41 }),
        maxBytes = smallCap,
      )
      assertNotNull("Exact cap must succeed", okResult.stagingName)
      assertEquals(smallCap, okResult.bytesWritten)
      assertNull(okResult.errorMessage)
      val stagedFile = File(File(tmpDir, "share-staging"), okResult.stagingName!!)
      assertTrue("Staged file must exist on success", stagedFile.exists())
      stagedFile.delete()

      val overResult = ShareIntentHandler.stageStreamBounded(
        filesDir = tmpDir,
        stream = ByteArrayInputStream(ByteArray(smallCap.toInt() + 1) { 0x42 }),
        maxBytes = smallCap,
      )
      assertNull("Oversized stream must fail", overResult.stagingName)
      assertNotNull(overResult.errorMessage)
      assertTrue(
        "Expected plain-English 'File is too large' error, got: ${overResult.errorMessage}",
        overResult.errorMessage!!.startsWith("File is too large"),
      )
      assertFalse(
        "Must not mention legacy 50 MiB limit",
        overResult.errorMessage!!.contains("50"),
      )
      val leftover = File(tmpDir, "share-staging").listFiles().orEmpty()
      assertEquals("Oversized partial file must be deleted", 0, leftover.size)
    } finally {
      tmpDir.deleteRecursively()
    }
  }
}
