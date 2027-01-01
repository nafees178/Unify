package org.unify.app.ui.redesign

/** Plain-English error representation that never exposes raw `ERROR_CODE_*` tokens to users. */
data class FriendlyError(
    val title: String,
    val message: String,
    val hint: String? = null,
    val technicalDetail: String? = null,
)

/**
 * Translates raw Rust/JNI/network error strings (including all `ERROR_CODE_*` values)
 * into calm, actionable plain-English copy while keeping raw text available behind an
 * expandable "Technical details" toggle.
 */
object UnifyErrorCopy {
    private val errorCodeRegex = Regex("ERROR_CODE_[A-Z0-9_]+")

    fun format(raw: String?, context: String? = null): FriendlyError {
        val cleaned = raw.orEmpty()
            .trim()
            .removePrefix("error:")
            .removePrefix("Error:")
            .trim()

        if (cleaned.isEmpty()) {
            return FriendlyError(
                title = "Something went wrong",
                message = "The action couldn't be completed.",
                hint = "Please try again in a moment.",
                technicalDetail = null,
            )
        }

        val upper = cleaned.uppercase()
        val lower = cleaned.lowercase()
        val tech = cleaned.takeIf { it.isNotBlank() }

        val mapped = when {
            upper.contains("ERROR_CODE_PERMISSION_REQUIRED") ||
                lower.contains("permission required") ||
                lower.contains("permission denied") ||
                lower.contains("not allowed") ||
                lower.contains("unauthorized") -> {
                if (context == "control" || lower.contains("input")) {
                    FriendlyError(
                        title = "Permission needed on your PC",
                        message = "Your PC hasn't allowed remote input from this phone yet.",
                        hint = "On Windows, open Unify → Devices → select this phone → turn on Remote input.",
                        technicalDetail = tech,
                    )
                } else {
                    FriendlyError(
                        title = "Permission required",
                        message = "This feature is turned off in device permissions.",
                        hint = "Check Permissions setup on this phone and the device's permissions on your PC.",
                        technicalDetail = tech,
                    )
                }
            }

            upper.contains("ERROR_CODE_OS_RESTRICTED") || lower.contains("restricted") -> FriendlyError(
                title = "Blocked by system settings",
                message = "Android or Windows restricted this action.",
                hint = "Open Permissions setup to review system access and restricted settings.",
                technicalDetail = tech,
            )

            upper.contains("ERROR_CODE_OFFLINE") ||
                lower.contains("offline") ||
                lower.contains("unreachable") ||
                lower.contains("connection refused") ||
                lower.contains("not connected") ||
                lower.contains("broken pipe") ||
                lower.contains("connection reset") -> FriendlyError(
                title = "Device is offline",
                message = "Unify couldn't reach the other device right now.",
                hint = "Make sure Unify is open on both devices and they're on the same local network.",
                technicalDetail = tech,
            )

            upper.contains("ERROR_CODE_TRANSIENT_IO") ||
                lower.contains("transient i/o") ||
                lower.contains("transient io") ||
                lower.contains("timeout") ||
                lower.contains("timed out") ||
                lower.contains("deadline") ||
                lower.contains("i/o error") -> FriendlyError(
                title = "Connection interrupted",
                message = "The local network request timed out or dropped briefly.",
                hint = "Check your Wi-Fi signal and try again.",
                technicalDetail = tech,
            )

            upper.contains("ERROR_CODE_BUSY") || lower.contains("busy") || lower.contains("already in use") -> FriendlyError(
                title = "Device is busy",
                message = "Another session is already using this feature.",
                hint = "Stop the active session first, then try again.",
                technicalDetail = tech,
            )

            upper.contains("ERROR_CODE_QUOTA") ||
                lower.contains("quota") ||
                lower.contains("no space") ||
                lower.contains("disk full") ||
                lower.contains("too large") ||
                lower.contains("limit exceeded") -> FriendlyError(
                title = "Storage or size limit reached",
                message = "There isn't enough space or the item exceeds the transfer limit.",
                hint = "Free up storage space or send fewer/smaller files.",
                technicalDetail = tech,
            )

            upper.contains("ERROR_CODE_UNSUPPORTED") || lower.contains("unsupported") || lower.contains("not supported") -> FriendlyError(
                title = "Not supported yet",
                message = "This device doesn't support that action with its current setup.",
                hint = "Make sure both Unify apps are up to date.",
                technicalDetail = tech,
            )

            upper.contains("ERROR_CODE_VERSION_MISMATCH") || lower.contains("version mismatch") || lower.contains("incompatible") -> FriendlyError(
                title = "App update needed",
                message = "The two devices are running incompatible versions of Unify.",
                hint = "Update Unify on both your phone and PC, then reconnect.",
                technicalDetail = tech,
            )

            upper.contains("ERROR_CODE_EXPIRED") || lower.contains("expired") -> FriendlyError(
                title = "Request expired",
                message = "This code or invitation timed out before it was confirmed.",
                hint = "Start a new pairing or request and confirm before it expires.",
                technicalDetail = tech,
            )

            upper.contains("ERROR_CODE_USER_DECLINED") || lower.contains("declined") || lower.contains("rejected") -> FriendlyError(
                title = "Request declined",
                message = "The other device declined this request.",
                hint = "Try again if you meant to allow it.",
                technicalDetail = tech,
            )

            upper.contains("ERROR_CODE_CANCELLED") || lower.contains("cancelled") || lower.contains("canceled") -> FriendlyError(
                title = "Cancelled",
                message = "The action was cancelled before finishing.",
                hint = null,
                technicalDetail = tech,
            )

            upper.contains("ERROR_CODE_REVOKED") || lower.contains("revoked") -> FriendlyError(
                title = "Device access removed",
                message = "This device is no longer trusted by the other side.",
                hint = "Pair both devices again using a QR code or nearby discovery.",
                technicalDetail = tech,
            )

            upper.contains("ERROR_CODE_UNTRUSTED") || lower.contains("untrusted") || lower.contains("certificate") -> FriendlyError(
                title = "Device isn't trusted",
                message = "Unify couldn't verify this device's pairing identity.",
                hint = "Remove the old entry and pair again with a fresh QR code.",
                technicalDetail = tech,
            )

            upper.contains("ERROR_CODE_INTEGRITY_FAILED") || lower.contains("integrity") || lower.contains("checksum") -> FriendlyError(
                title = "Verification failed",
                message = "The transferred data didn't pass its safety check.",
                hint = "Try sending it again over a stable connection.",
                technicalDetail = tech,
            )

            upper.contains("ERROR_CODE_CONFLICT") || lower.contains("conflict") || lower.contains("already exists") -> FriendlyError(
                title = "Conflict detected",
                message = "This action conflicted with an existing session or device entry.",
                hint = "Wait a moment or refresh your devices list and try again.",
                technicalDetail = tech,
            )

            upper.contains("ERROR_CODE_NOT_FOUND") || lower.contains("not found") || lower.contains("missing") -> FriendlyError(
                title = "Item not found",
                message = "The requested device, file, or session is no longer available.",
                hint = "Refresh and try again.",
                technicalDetail = tech,
            )

            upper.contains("ERROR_CODE_INVALID_ARGUMENT") || lower.contains("invalid argument") || lower.contains("invalid") || lower.contains("malformed") -> FriendlyError(
                title = "Invalid input",
                message = "Some of the details provided couldn't be understood.",
                hint = "Double-check the address, code, or selected file and try again.",
                technicalDetail = tech,
            )

            upper.contains("ERROR_CODE_UNSPECIFIED") -> FriendlyError(
                title = "Couldn't complete action",
                message = "An unexpected issue interrupted this request.",
                hint = "Try again or check Connection troubleshooting if it keeps happening.",
                technicalDetail = tech,
            )

            else -> {
                val scrubbed = errorCodeRegex.replace(cleaned, "").trim(' ', ':', '-', '.')
                    .ifBlank { "An unexpected issue interrupted this request." }
                FriendlyError(
                    title = "Couldn't complete action",
                    message = scrubbed.replaceFirstChar { it.uppercase() },
                    hint = "Try again or open Diagnostics for more info.",
                    technicalDetail = tech,
                )
            }
        }

        return mapped
    }

    /** Short one-line plain-English summary safe for Toasts and compact status lines. */
    fun shortMessage(raw: String?, context: String? = null): String {
        val err = format(raw, context)
        return if (err.message.isNotBlank()) "${err.title}: ${err.message}" else err.title
    }

    /** Returns true if a raw JNI bridge response represents an error. */
    fun isErrorResponse(raw: String?): Boolean {
        val s = raw?.trim().orEmpty()
        return s.startsWith("error:", ignoreCase = true) || errorCodeRegex.containsMatchIn(s)
    }
}
