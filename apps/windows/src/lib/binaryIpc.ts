/**
 * Shared binary IPC normalization and media packet batch parser for Unify.
 *
 * Tauri's `tauri::ipc::Response` delivers raw bytes across WebView2, which at
 * runtime may arrive as an ArrayBuffer, a typed array view (e.g. Uint8Array)
 * with a non-zero byteOffset, or a serialized byte array. Always normalize
 * before constructing a DataView or slicing payloads.
 */

export interface MediaPacket {
  length: number;
  sequence: number;
  timestampUs: number;
  keyFrame: boolean;
  payload: Uint8Array;
}

export const MEDIA_PACKET_HEADER_BYTES = 21;

export function normalizeBinaryResponse(raw: unknown): Uint8Array {
  if (raw instanceof ArrayBuffer) {
    return new Uint8Array(raw);
  }
  if (ArrayBuffer.isView(raw)) {
    return new Uint8Array(raw.buffer, raw.byteOffset, raw.byteLength);
  }
  if (Array.isArray(raw)) {
    const out = new Uint8Array(raw.length);
    for (let i = 0; i < raw.length; i++) {
      const value = raw[i];
      if (typeof value !== "number" || !Number.isInteger(value) || value < 0 || value > 255) {
        throw new TypeError(`Invalid byte value at index ${i} in binary IPC array response`);
      }
      out[i] = value;
    }
    return out;
  }
  // Handle Tauri/WebView2 ArrayBuffer-like cross-realm instances
  if (
    typeof raw === "object" &&
    raw !== null &&
    Object.prototype.toString.call(raw) === "[object ArrayBuffer]"
  ) {
    return new Uint8Array(raw as ArrayBuffer);
  }
  const kind =
    raw === null
      ? "null"
      : typeof raw === "object"
        ? (raw as object).constructor?.name ?? typeof raw
        : typeof raw;
  throw new TypeError(
    `Unexpected binary IPC response type: ${kind}. Expected ArrayBuffer, Uint8Array, or byte array.`,
  );
}

export function parseMediaPacketBatch(
  raw: unknown,
  options?: { exactPayloadLength?: number; label?: string },
): MediaPacket[] {
  const label = options?.label ?? "media";
  const bytes = normalizeBinaryResponse(raw);
  if (bytes.byteLength === 0) {
    return [];
  }
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const packets: MediaPacket[] = [];
  let offset = 0;
  while (offset < view.byteLength) {
    if (offset + MEDIA_PACKET_HEADER_BYTES > view.byteLength) {
      throw new Error(
        `Truncated ${label} packet header at byte ${offset} (remaining ${view.byteLength - offset}, need ${MEDIA_PACKET_HEADER_BYTES})`,
      );
    }
    const length = view.getUint32(offset, true);
    const sequence = Number(view.getBigUint64(offset + 4, true));
    const timestampUs = Number(view.getBigUint64(offset + 12, true));
    const keyFrame = view.getUint8(offset + 20) !== 0;
    offset += MEDIA_PACKET_HEADER_BYTES;

    if (length === 0) {
      throw new Error(`Invalid empty ${label} packet payload (sequence ${sequence})`);
    }
    if (options?.exactPayloadLength !== undefined && length !== options.exactPayloadLength) {
      throw new Error(
        `Invalid ${label} packet length ${length} (expected ${options.exactPayloadLength})`,
      );
    }
    if (offset + length > view.byteLength) {
      throw new Error(
        `Truncated ${label} packet payload at byte ${offset} (need ${length}, remaining ${view.byteLength - offset})`,
      );
    }

    const payload = bytes.subarray(offset, offset + length);
    offset += length;
    packets.push({ length, sequence, timestampUs, keyFrame, payload });
  }
  return packets;
}
