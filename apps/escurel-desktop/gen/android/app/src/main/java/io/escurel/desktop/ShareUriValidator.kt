package io.escurel.desktop

import android.net.Uri
import java.io.ByteArrayOutputStream
import java.nio.charset.StandardCharsets
import java.util.Locale

data class ShareUriValidationResult(
  val allowed: Boolean,
  val reasonCode: String? = null,
  val userMessage: String? = null,
) {
  companion object {
    val ALLOWED = ShareUriValidationResult(allowed = true)

    fun reject(reasonCode: String, userMessage: String): ShareUriValidationResult =
      ShareUriValidationResult(allowed = false, reasonCode = reasonCode, userMessage = userMessage)
  }
}

/**
 * Pure, JVM-testable validator for incoming Android share/view URIs.
 *
 * Security invariants (P1-2):
 * - Accepts ONLY `content://` URIs (rejects `file://` and every other scheme immediately).
 * - Rejects any URI whose authority matches Escurel's own package name or any sub-authority
 *   (e.g. `${packageName}.fileprovider`), including Android multi-user `0@authority` prefixes
 *   and percent-encoded authorities.
 * - Rejects any decoded path, query, or fragment targeting Escurel's app-private directories,
 *   `/proc/`, NUL bytes, or `..` traversal segments.
 * - Never includes raw URI values in error messages or reason codes.
 */
object ShareUriValidator {
  private const val MAX_DECODE_PASSES = 3

  fun validate(
    uri: Uri,
    ownPackageName: String,
    appPrivateDirs: Collection<String> = emptyList(),
  ): ShareUriValidationResult {
    val byString = validateUriString(uri.toString(), ownPackageName, appPrivateDirs)
    if (!byString.allowed) return byString

    return validateParts(
      scheme = uri.scheme,
      rawAuthority = uri.encodedAuthority ?: uri.authority,
      rawPath = uri.encodedPath ?: uri.path,
      rawQuery = uri.encodedQuery ?: uri.query,
      rawFragment = uri.encodedFragment ?: uri.fragment,
      ownPackageName = ownPackageName,
      appPrivateDirs = appPrivateDirs,
    )
  }

  fun validateUriString(
    rawUri: String?,
    ownPackageName: String,
    appPrivateDirs: Collection<String> = emptyList(),
  ): ShareUriValidationResult {
    if (rawUri.isNullOrBlank()) {
      return ShareUriValidationResult.reject("invalid_uri", "Unsupported shared file URI.")
    }
    if (rawUri.any { it == '\u0000' || it.isISOControl() }) {
      return ShareUriValidationResult.reject("invalid_uri", "Unsupported shared file URI.")
    }

    val colonIdx = rawUri.indexOf(':')
    if (colonIdx <= 0) {
      return ShareUriValidationResult.reject("invalid_uri", "Unsupported shared file URI.")
    }
    val scheme = rawUri.substring(0, colonIdx)
    if (!isValidSchemeToken(scheme)) {
      return ShareUriValidationResult.reject("invalid_uri", "Unsupported shared file URI.")
    }
    if (!scheme.equals("content", ignoreCase = true)) {
      return ShareUriValidationResult.reject(
        "unsupported_scheme",
        "Only content:// files can be shared with Escurel.",
      )
    }

    val afterColon = rawUri.substring(colonIdx + 1)
    if (!afterColon.startsWith("//")) {
      return ShareUriValidationResult.reject("missing_authority", "Unsupported shared file URI.")
    }
    val afterSlashes = afterColon.substring(2)
    var authEnd = afterSlashes.length
    for (i in afterSlashes.indices) {
      val ch = afterSlashes[i]
      if (ch == '/' || ch == '?' || ch == '#') {
        authEnd = i
        break
      }
    }
    val rawAuthority = afterSlashes.substring(0, authEnd)
    val remainder = afterSlashes.substring(authEnd)
    val hashIdx = remainder.indexOf('#')
    val beforeFragment = if (hashIdx >= 0) remainder.substring(0, hashIdx) else remainder
    val rawFragment = if (hashIdx >= 0) remainder.substring(hashIdx + 1) else null
    val queryIdx = beforeFragment.indexOf('?')
    val rawPath = if (queryIdx >= 0) beforeFragment.substring(0, queryIdx) else beforeFragment
    val rawQuery = if (queryIdx >= 0) beforeFragment.substring(queryIdx + 1) else null

    return validateParts(
      scheme = scheme,
      rawAuthority = rawAuthority,
      rawPath = rawPath,
      rawQuery = rawQuery,
      rawFragment = rawFragment,
      ownPackageName = ownPackageName,
      appPrivateDirs = appPrivateDirs,
    )
  }

  fun validateParts(
    scheme: String?,
    rawAuthority: String?,
    rawPath: String?,
    rawQuery: String?,
    rawFragment: String?,
    ownPackageName: String,
    appPrivateDirs: Collection<String> = emptyList(),
  ): ShareUriValidationResult {
    val pkg = ownPackageName.trim().lowercase(Locale.ROOT)
    if (pkg.isEmpty()) {
      return ShareUriValidationResult.reject("invalid_package", "Could not verify shared file URI.")
    }

    if (scheme == null || !scheme.equals("content", ignoreCase = true)) {
      return ShareUriValidationResult.reject(
        "unsupported_scheme",
        "Only content:// files can be shared with Escurel.",
      )
    }

    if (rawAuthority.isNullOrBlank()) {
      return ShareUriValidationResult.reject("missing_authority", "Unsupported shared file URI.")
    }

    val decodedAuthority = decodePercentRepeated(rawAuthority)
      ?: return ShareUriValidationResult.reject("invalid_authority", "Unsupported shared file URI.")
    val authNorm = decodedAuthority.trim().lowercase(Locale.ROOT)
    if (authNorm.isEmpty() ||
      authNorm.any { it.isWhitespace() || it.isISOControl() || it == '/' || it == '\\' }
    ) {
      return ShareUriValidationResult.reject("invalid_authority", "Unsupported shared file URI.")
    }

    val withoutUser = authNorm.substringAfterLast('@')
    val hostOnly = withoutUser.substringBefore(':')
    if (hostOnly.isEmpty()) {
      return ShareUriValidationResult.reject("missing_authority", "Unsupported shared file URI.")
    }

    if (matchesOwnPackage(authNorm, pkg) ||
      matchesOwnPackage(withoutUser, pkg) ||
      matchesOwnPackage(hostOnly, pkg)
    ) {
      return ShareUriValidationResult.reject(
        "own_package_authority",
        "Cannot share Escurel's own internal files.",
      )
    }

    val escapedPkg = Regex.escape(pkg)
    val privatePatterns = listOf(
      Regex("""(^|[/:=&])data/data/$escapedPkg($|[/:&#?])"""),
      Regex("""(^|[/:=&])data/user(_de)?/\d+/$escapedPkg($|[/:&#?])"""),
      Regex("""(^|[/:=&])mnt/expand/[^/]+/user/\d+/$escapedPkg($|[/:&#?])"""),
      Regex("""(^|[/:=&])android/data/$escapedPkg($|[/:&#?])"""),
      Regex("""(^|[/:=&])proc/(self|\d+)($|[/:&#?])"""),
    )

    val normalizedPrivateDirs = appPrivateDirs
      .mapNotNull { dir ->
        val norm = normalizePathSlashes(dir.trim().lowercase(Locale.ROOT)).trimEnd('/')
        norm.ifEmpty { null }
      }

    for (component in listOf(rawPath, rawQuery, rawFragment)) {
      if (component.isNullOrEmpty()) continue
      val decoded = decodePercentRepeated(component)
        ?: return ShareUriValidationResult.reject("app_private_path", "Shared file path is not allowed.")
      val norm = normalizePathSlashes(decoded.lowercase(Locale.ROOT))

      if (hasParentTraversalSegment(norm)) {
        return ShareUriValidationResult.reject("path_traversal", "Shared file path is not allowed.")
      }

      if (privatePatterns.any { it.containsMatchIn(norm) }) {
        return ShareUriValidationResult.reject(
          "app_private_path",
          "Cannot share Escurel's own internal files.",
        )
      }

      for (privateDir in normalizedPrivateDirs) {
        val idx = norm.indexOf(privateDir)
        if (idx >= 0) {
          val after = idx + privateDir.length
          if (after == norm.length || norm[after] == '/' || norm[after] == ':' ||
            norm[after] == '&' || norm[after] == '#' || norm[after] == '?'
          ) {
            return ShareUriValidationResult.reject(
              "app_private_path",
              "Cannot share Escurel's own internal files.",
            )
          }
        }
      }
    }

    return ShareUriValidationResult.ALLOWED
  }

  private fun matchesOwnPackage(authorityCandidate: String, pkg: String): Boolean {
    return authorityCandidate == pkg || authorityCandidate.startsWith("$pkg.")
  }

  private fun isValidSchemeToken(scheme: String): Boolean {
    if (scheme.isEmpty()) return false
    val first = scheme[0]
    if (first !in 'A'..'Z' && first !in 'a'..'z') return false
    for (i in 1 until scheme.length) {
      val ch = scheme[i]
      val ok = ch in 'A'..'Z' || ch in 'a'..'z' || ch in '0'..'9' || ch == '+' || ch == '-' || ch == '.'
      if (!ok) return false
    }
    return true
  }

  private fun normalizePathSlashes(raw: String): String {
    val withForward = raw.replace('\\', '/')
    val sb = StringBuilder(withForward.length)
    var prevSlash = false
    for (ch in withForward) {
      if (ch == '/') {
        if (!prevSlash) sb.append(ch)
        prevSlash = true
      } else {
        sb.append(ch)
        prevSlash = false
      }
    }
    return sb.toString()
  }

  private fun hasParentTraversalSegment(normalized: String): Boolean {
    return normalized.split('/', ':', '&', '=', '?').any { it == ".." }
  }

  /**
   * Decodes valid `%XX` UTF-8 sequences up to [MAX_DECODE_PASSES] times to defeat double/triple
   * encoding. Returns `null` if a NUL byte (`0x00`) is encountered.
   */
  private fun decodePercentRepeated(input: String): String? {
    var current = input
    repeat(MAX_DECODE_PASSES) {
      if (current.indexOf('\u0000') >= 0) return null
      val decoded = decodePercentOnce(current) ?: return null
      if (decoded == current) return current
      current = decoded
    }
    return if (current.indexOf('\u0000') >= 0) null else current
  }

  private fun decodePercentOnce(input: String): String? {
    if (input.indexOf('%') < 0) return input
    val out = ByteArrayOutputStream(input.length)
    var i = 0
    while (i < input.length) {
      val ch = input[i]
      if (ch == '%' && i + 2 < input.length) {
        val hi = hexDigit(input[i + 1])
        val lo = hexDigit(input[i + 2])
        if (hi >= 0 && lo >= 0) {
          val b = (hi shl 4) or lo
          if (b == 0) return null
          out.write(b)
          i += 3
          continue
        }
      }
      val bytes = ch.toString().toByteArray(StandardCharsets.UTF_8)
      out.write(bytes)
      i++
    }
    return String(out.toByteArray(), StandardCharsets.UTF_8)
  }

  private fun hexDigit(ch: Char): Int = when (ch) {
    in '0'..'9' -> ch - '0'
    in 'a'..'f' -> ch - 'a' + 10
    in 'A'..'F' -> ch - 'A' + 10
    else -> -1
  }
}
