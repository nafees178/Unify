export interface FriendlyError {
  title: string;
  description: string;
  hint?: string;
  primaryLabel?: string;
  technicalDetail: string;
  isPermission?: boolean;
}

function rawMessageOf(input: unknown): string {
  if (!input) return "Unknown error";
  if (typeof input === "string") return input.trim() || "Unknown error";
  if (input instanceof Error) return input.message.trim() || input.name || "Unknown error";
  if (typeof input === "object" && "message" in input && typeof (input as { message: unknown }).message === "string") {
    return (input as { message: string }).message.trim() || "Unknown error";
  }
  try {
    return String(input);
  } catch {
    return "Unknown error";
  }
}

/** Strip raw `ERROR_CODE_*` tokens so they never surface directly in user-facing copy. */
function scrubErrorCodes(text: string): string {
  return text
    .replace(/\bERROR_CODE_[A-Z0-9_]+\b:?\s*/g, "")
    .replace(/\s{2,}/g, " ")
    .trim();
}

export function formatSasCode(code: string | null | undefined): string {
  if (!code) return "— — —";
  const digits = code.replace(/\s+/g, "");
  if (digits.length === 6) return `${digits.slice(0, 3)} ${digits.slice(3)}`;
  return digits.replace(/(.{3})/g, "$1 ").trim();
}

export function humanizeSessionKind(kind: string): string {
  switch (kind) {
    case "windows_display":
      return "Extended display";
    case "android_mirror":
    case "screen_mirror":
      return "Screen mirror";
    case "android_camera":
      return "Phone camera";
    case "wireless_mic":
      return "Wireless microphone";
    case "windows_audio":
      return "PC audio";
    default:
      return kind.replace(/_/g, " ").replace(/^\w/, ch => ch.toUpperCase());
  }
}

export function toFriendlyError(input: unknown): FriendlyError {
  const technicalDetail = rawMessageOf(input);
  const lower = technicalDetail.toLowerCase();

  if (
    lower.includes("error_code_permission_required") ||
    lower.includes("permission required") ||
    lower.includes("permission_required") ||
    lower.includes("not authorized") ||
    lower.includes("not granted") ||
    (lower.includes("permission") && (lower.includes("denied") || lower.includes("grant") || lower.includes("allow")))
  ) {
    return {
      title: "Permission needed on the other device",
      description: "The receiving device hasn't allowed this Unify capability yet.",
      hint: "Open Devices → select the device → Permissions, enable the toggle, then try again.",
      primaryLabel: "Open device permissions",
      technicalDetail,
      isPermission: true,
    };
  }

  if (
    lower.includes("error_code_offline") ||
    lower.includes("offline") ||
    lower.includes("not reachable") ||
    lower.includes("unreachable") ||
    lower.includes("connection refused") ||
    lower.includes("no route to host") ||
    lower.includes("econnrefused") ||
    lower.includes("ehostunreach")
  ) {
    return {
      title: "Device is offline or unreachable",
      description: "Unify couldn't reach the other device over your local network.",
      hint: "Make sure Unify is open on both devices and they're on the same Wi-Fi (not a guest or isolated network).",
      primaryLabel: "Retry",
      technicalDetail,
    };
  }

  if (
    lower.includes("error_code_timeout") ||
    lower.includes("timed out") ||
    lower.includes("timeout") ||
    lower.includes("deadline exceeded")
  ) {
    return {
      title: "Connection timed out",
      description: "The other device didn't respond in time.",
      hint: "Wake the device screen, confirm both are on the same local network, and try again.",
      primaryLabel: "Retry",
      technicalDetail,
    };
  }

  if (
    lower.includes("error_code_busy") ||
    lower.includes("already active") ||
    lower.includes("in use") ||
    lower.includes("busy")
  ) {
    return {
      title: "Session already in use",
      description: "Another stream or operation is currently using this device or resource.",
      hint: "Stop the active session first, or wait a moment and try again.",
      primaryLabel: "Retry",
      technicalDetail,
    };
  }

  if (
    lower.includes("error_code_quota") ||
    lower.includes("quota") ||
    lower.includes("limit exceeded") ||
    lower.includes("too large") ||
    lower.includes("disk full") ||
    lower.includes("no space")
  ) {
    return {
      title: "Storage or transfer limit reached",
      description: "There isn't enough space or capacity to complete this action.",
      hint: "Free up disk space or send fewer/smaller files at once.",
      technicalDetail,
    };
  }

  if (
    lower.includes("nvenc") ||
    lower.includes("amf") ||
    lower.includes("qsv") ||
    lower.includes("hardware encoder") ||
    lower.includes("encoder failed") ||
    lower.includes("cannot load nvcuda")
  ) {
    return {
      title: "Hardware video encoder unavailable",
      description: "Your GPU encoder couldn't start with these display settings.",
      hint: "Try safe settings (720p · 30 FPS) to fall back to software encoding automatically.",
      primaryLabel: "Retry safe settings",
      technicalDetail,
    };
  }

  if (lower.includes("ffmpeg")) {
    return {
      title: "Video streaming engine stopped",
      description: "The local video encoder exited unexpectedly while streaming your display.",
      hint: "Try restarting the virtual display or switching to safe settings (720p · 30 FPS).",
      primaryLabel: "Retry safe settings",
      technicalDetail,
    };
  }

  if (
    lower.includes("pipe") ||
    lower.includes("vdd") ||
    lower.includes("mttvdd") ||
    lower.includes("iddcx") ||
    lower.includes("virtual display")
  ) {
    return {
      title: "Virtual display driver needs attention",
      description: "Windows couldn't communicate with the Unify Virtual Display Driver.",
      hint: "Restart the virtual display or reinstall it in Settings → System Components.",
      primaryLabel: "Restart virtual display",
      technicalDetail,
    };
  }

  if (
    lower.includes("error_code_unsupported") ||
    lower.includes("unsupported") ||
    lower.includes("not supported") ||
    lower.includes("webcodecs") ||
    lower.includes("videodecoder")
  ) {
    return {
      title: "Feature not supported here",
      description: "This device or runtime doesn't support the requested capability or codec.",
      hint: "Try a lower resolution preset or check Settings → System Components.",
      technicalDetail,
    };
  }

  if (
    lower.includes("error_code_invalid_argument") ||
    lower.includes("invalid argument") ||
    lower.includes("invalid_argument") ||
    lower.includes("malformed")
  ) {
    return {
      title: "Invalid setting or request",
      description: "One of the selected options wasn't accepted by the other device.",
      hint: "Reset to the default preset and try again.",
      technicalDetail,
    };
  }

  if (lower.includes("tauri runtime unavailable") || lower.includes("desktop runtime unavailable")) {
    return {
      title: "Open in Unify Desktop",
      description: "This feature requires the native Unify Desktop app runtime.",
      hint: "Launch the installed Unify Windows app instead of a standalone browser tab.",
      technicalDetail,
    };
  }

  if (lower.includes("decoder")) {
    return {
      title: "Video decoder reset",
      description: "The live video stream hit a temporary decoding glitch.",
      hint: "Wait a moment for the next keyframe, or stop and restart the stream.",
      primaryLabel: "Retry",
      technicalDetail,
    };
  }

  const cleaned = scrubErrorCodes(technicalDetail);
  const looksTechnical =
    technicalDetail.includes("ERROR_CODE_") ||
    cleaned.length > 160 ||
    /[\\{}[\]]|stderr|stack|0x[0-9a-f]+/i.test(technicalDetail);

  return {
    title: "Something went wrong",
    description: looksTechnical
      ? "Unify ran into an unexpected problem completing this action."
      : cleaned || "Unify couldn't complete this action right now.",
    hint: looksTechnical ? "Expand Technical details below or copy diagnostics if this keeps happening." : undefined,
    technicalDetail,
  };
}
