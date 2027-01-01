#pragma once

#include <cstdint>
#include <windows.h>

// {D4A7C3E2-6B91-4F58-A2E4-9C1F3B8D7E52}
inline constexpr CLSID CLSID_UnifyVirtualCamera = {
    0xd4a7c3e2, 0x6b91, 0x4f58, {0xa2, 0xe4, 0x9c, 0x1f, 0x3b, 0x8d, 0x7e, 0x52}
};

inline constexpr const wchar_t* UNIFY_VCAM_CLSID_STR = L"{D4A7C3E2-6B91-4F58-A2E4-9C1F3B8D7E52}";
inline constexpr const wchar_t* UNIFY_VCAM_FRIENDLY_NAME = L"Unify Camera";
inline constexpr const wchar_t* UNIFY_VCAM_CLASS_DESC = L"Unify Virtual Camera Source";

inline constexpr const wchar_t* UNIFY_VCAM_SHM_GLOBAL = L"Global\\UnifyVirtualCam_v1";
inline constexpr const wchar_t* UNIFY_VCAM_SHM_LOCAL = L"Local\\UnifyVirtualCam_v1";

inline constexpr uint32_t UNIFY_VCAM_MAGIC = 0x43564E55u; // "UNVC" little-endian
inline constexpr uint32_t UNIFY_VCAM_VERSION = 1u;
inline constexpr uint32_t UNIFY_VCAM_MAX_WIDTH = 1920u;
inline constexpr uint32_t UNIFY_VCAM_MAX_HEIGHT = 1080u;
inline constexpr uint32_t UNIFY_VCAM_SLOT_BYTES = UNIFY_VCAM_MAX_WIDTH * UNIFY_VCAM_MAX_HEIGHT * 4u;
inline constexpr int64_t UNIFY_VCAM_STALE_MS = 2000;

enum UnifyVCamFormat : uint32_t {
    UNIFY_VCAM_FMT_NV12 = 1u,
    UNIFY_VCAM_FMT_BGRA = 2u,
};

#pragma pack(push, 8)
struct UnifyVCamHeader {
    uint32_t magic;            // offset 0:  'UNVC' = 0x43564E55
    uint32_t version;          // offset 4:  1
    uint32_t width;            // offset 8:  active frame width
    uint32_t height;           // offset 12: active frame height
    uint32_t stride;           // offset 16: row stride in bytes (Y-plane stride for NV12, row bytes for BGRA)
    uint32_t format;           // offset 20: 1 = NV12, 2 = BGRA
    uint32_t slot_capacity;    // offset 24: bytes per double-buffer slot (UNIFY_VCAM_SLOT_BYTES)
    uint32_t active_slot;      // offset 28: 0 or 1
    uint64_t sequence;         // offset 32: monotonic frame counter (bumped after pixel write)
    int64_t  timestamp_100ns;  // offset 40: frame timestamp in 100ns units
    int64_t  updated_unix_ms;  // offset 48: wall-clock Unix epoch ms (for >2s stale detection)
    uint32_t data_bytes;       // offset 56: valid bytes in active slot
    uint32_t reserved;         // offset 60: 0
};
#pragma pack(pop)

static_assert(sizeof(UnifyVCamHeader) == 64, "UnifyVCamHeader must be exactly 64 bytes");

inline constexpr size_t UNIFY_VCAM_MAPPING_BYTES =
    sizeof(UnifyVCamHeader) + static_cast<size_t>(UNIFY_VCAM_SLOT_BYTES) * 2u;

extern "C" {
HRESULT __stdcall UnifyVCamStartSession(const wchar_t* friendlyName);
HRESULT __stdcall UnifyVCamStopSession();
}
