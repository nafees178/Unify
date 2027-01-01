#include "frame_reader.hpp"
#include "../include/virtual_camera_protocol.hpp"

#include <algorithm>
#include <atomic>
#include <cstring>
#include <vector>

namespace unify::camera {

namespace {

inline uint8_t clamp_u8(int v) {
    return static_cast<uint8_t>(v < 0 ? 0 : (v > 255 ? 255 : v));
}

inline void rgb_to_yuv(uint8_t r, uint8_t g, uint8_t b, uint8_t& y, uint8_t& u, uint8_t& v) {
    y = clamp_u8(((66 * r + 129 * g + 25 * b + 128) >> 8) + 16);
    u = clamp_u8(((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128);
    v = clamp_u8(((112 * r - 94 * g - 18 * b + 128) >> 8) + 128);
}

inline void yuv_to_bgr(uint8_t y, uint8_t u, uint8_t v, uint8_t& b, uint8_t& g, uint8_t& r) {
    const int c = static_cast<int>(y) - 16;
    const int d = static_cast<int>(u) - 128;
    const int e = static_cast<int>(v) - 128;
    r = clamp_u8((298 * c + 409 * e + 128) >> 8);
    g = clamp_u8((298 * c - 100 * d - 208 * e + 128) >> 8);
    b = clamp_u8((298 * c + 516 * d + 128) >> 8);
}

void copy_or_scale_nv12(
    const uint8_t* src,
    uint32_t srcW,
    uint32_t srcH,
    uint32_t srcStride,
    uint8_t* dst,
    uint32_t dstW,
    uint32_t dstH) {
    const uint8_t* srcY = src;
    const uint8_t* srcUV = src + static_cast<size_t>(srcStride) * srcH;
    uint8_t* dstY = dst;
    uint8_t* dstUV = dst + static_cast<size_t>(dstW) * dstH;

    if (srcW == dstW && srcH == dstH) {
        if (srcStride == dstW) {
            std::memcpy(dstY, srcY, static_cast<size_t>(dstW) * dstH);
            std::memcpy(dstUV, srcUV, static_cast<size_t>(dstW) * (dstH / 2));
        } else {
            for (uint32_t y = 0; y < dstH; ++y) {
                std::memcpy(dstY + static_cast<size_t>(y) * dstW,
                            srcY + static_cast<size_t>(y) * srcStride,
                            dstW);
            }
            for (uint32_t y = 0; y < dstH / 2; ++y) {
                std::memcpy(dstUV + static_cast<size_t>(y) * dstW,
                            srcUV + static_cast<size_t>(y) * srcStride,
                            dstW);
            }
        }
        return;
    }

    for (uint32_t y = 0; y < dstH; ++y) {
        const uint32_t sy = (y * srcH) / dstH;
        const uint8_t* srow = srcY + static_cast<size_t>(sy) * srcStride;
        uint8_t* drow = dstY + static_cast<size_t>(y) * dstW;
        for (uint32_t x = 0; x < dstW; ++x) {
            drow[x] = srow[(x * srcW) / dstW];
        }
    }
    const uint32_t dstHalfH = dstH / 2;
    const uint32_t srcHalfH = srcH / 2;
    const uint32_t dstHalfW = dstW / 2;
    const uint32_t srcHalfW = srcW / 2;
    for (uint32_t y = 0; y < dstHalfH; ++y) {
        const uint32_t sy = (y * srcHalfH) / dstHalfH;
        const uint8_t* srow = srcUV + static_cast<size_t>(sy) * srcStride;
        uint8_t* drow = dstUV + static_cast<size_t>(y) * dstW;
        for (uint32_t x = 0; x < dstHalfW; ++x) {
            const uint32_t sx = ((x * srcHalfW) / dstHalfW) * 2u;
            drow[x * 2u] = srow[sx];
            drow[x * 2u + 1u] = srow[sx + 1u];
        }
    }
}

void convert_nv12_to_rgb32(
    const uint8_t* src,
    uint32_t srcW,
    uint32_t srcH,
    uint32_t srcStride,
    uint8_t* dst,
    uint32_t dstW,
    uint32_t dstH) {
    const uint8_t* srcY = src;
    const uint8_t* srcUV = src + static_cast<size_t>(srcStride) * srcH;

    for (uint32_t y = 0; y < dstH; ++y) {
        const uint32_t sy = (y * srcH) / dstH;
        const uint8_t* yRow = srcY + static_cast<size_t>(sy) * srcStride;
        const uint8_t* uvRow = srcUV + static_cast<size_t>(sy / 2u) * srcStride;
        uint8_t* drow = dst + static_cast<size_t>(y) * dstW * 4u;
        for (uint32_t x = 0; x < dstW; ++x) {
            const uint32_t sx = (x * srcW) / dstW;
            const uint32_t uvIdx = (sx & ~1u);
            uint8_t b, g, r;
            yuv_to_bgr(yRow[sx], uvRow[uvIdx], uvRow[uvIdx + 1u], b, g, r);
            drow[x * 4u + 0u] = b;
            drow[x * 4u + 1u] = g;
            drow[x * 4u + 2u] = r;
            drow[x * 4u + 3u] = 0xFFu;
        }
    }
}

void copy_or_scale_bgra_to_rgb32(
    const uint8_t* src,
    uint32_t srcW,
    uint32_t srcH,
    uint32_t srcStride,
    uint8_t* dst,
    uint32_t dstW,
    uint32_t dstH) {
    if (srcW == dstW && srcH == dstH) {
        for (uint32_t y = 0; y < dstH; ++y) {
            std::memcpy(dst + static_cast<size_t>(y) * dstW * 4u,
                        src + static_cast<size_t>(y) * srcStride,
                        static_cast<size_t>(dstW) * 4u);
        }
        return;
    }
    for (uint32_t y = 0; y < dstH; ++y) {
        const uint32_t sy = (y * srcH) / dstH;
        const uint8_t* srow = src + static_cast<size_t>(sy) * srcStride;
        uint8_t* drow = dst + static_cast<size_t>(y) * dstW * 4u;
        for (uint32_t x = 0; x < dstW; ++x) {
            const uint32_t sx = ((x * srcW) / dstW) * 4u;
            drow[x * 4u + 0u] = srow[sx + 0u];
            drow[x * 4u + 1u] = srow[sx + 1u];
            drow[x * 4u + 2u] = srow[sx + 2u];
            drow[x * 4u + 3u] = 0xFFu;
        }
    }
}

void convert_bgra_to_nv12(
    const uint8_t* src,
    uint32_t srcW,
    uint32_t srcH,
    uint32_t srcStride,
    uint8_t* dst,
    uint32_t dstW,
    uint32_t dstH) {
    uint8_t* dstY = dst;
    uint8_t* dstUV = dst + static_cast<size_t>(dstW) * dstH;

    for (uint32_t y = 0; y < dstH; ++y) {
        const uint32_t sy = (y * srcH) / dstH;
        const uint8_t* srow = src + static_cast<size_t>(sy) * srcStride;
        uint8_t* yRow = dstY + static_cast<size_t>(y) * dstW;
        uint8_t* uvRow = (y % 2u == 0u) ? (dstUV + static_cast<size_t>(y / 2u) * dstW) : nullptr;
        for (uint32_t x = 0; x < dstW; ++x) {
            const uint32_t sx = ((x * srcW) / dstW) * 4u;
            const uint8_t b = srow[sx + 0u];
            const uint8_t g = srow[sx + 1u];
            const uint8_t r = srow[sx + 2u];
            uint8_t yy, u, v;
            rgb_to_yuv(r, g, b, yy, u, v);
            yRow[x] = yy;
            if (uvRow && (x % 2u == 0u)) {
                uvRow[x] = u;
                uvRow[x + 1u] = v;
            }
        }
    }
}

} // namespace

SharedFrameReader::~SharedFrameReader() {
    close();
}

void SharedFrameReader::close() {
    if (view_) {
        UnmapViewOfFile(view_);
        view_ = nullptr;
    }
    if (mapping_) {
        CloseHandle(mapping_);
        mapping_ = nullptr;
    }
}

bool SharedFrameReader::ensure_mapped() {
    if (view_) {
        return true;
    }
    // Rate-limit OpenFileMappingW probes when no producer is running (~4 Hz)
    const int64_t now = static_cast<int64_t>(GetTickCount64());
    if (last_open_attempt_ms_ != 0 && (now - last_open_attempt_ms_) < 250) {
        return false;
    }
    last_open_attempt_ms_ = now;

    HANDLE h = OpenFileMappingW(FILE_MAP_READ, FALSE, UNIFY_VCAM_SHM_GLOBAL);
    if (!h) {
        h = OpenFileMappingW(FILE_MAP_READ, FALSE, UNIFY_VCAM_SHM_LOCAL);
    }
    if (!h) {
        return false;
    }

    const void* p = MapViewOfFile(h, FILE_MAP_READ, 0, 0, UNIFY_VCAM_MAPPING_BYTES);
    if (!p) {
        CloseHandle(h);
        return false;
    }

    mapping_ = h;
    view_ = static_cast<const uint8_t*>(p);
    return true;
}

void SharedFrameReader::generate_standby(
    uint8_t* dst,
    uint32_t dstWidth,
    uint32_t dstHeight,
    OutputFormat dstFormat) {
    // Dark graphite #101318 background
    constexpr uint8_t kBgR = 0x10, kBgG = 0x13, kBgB = 0x18;
    // Subtle indigo #6366F1 accent bar
    constexpr uint8_t kAcR = 0x63, kAcG = 0x66, kAcB = 0xF1;
    // Soft muted slate #1F2430 frame hairline & track
    constexpr uint8_t kTrR = 0x1F, kTrG = 0x24, kTrB = 0x30;

    const uint32_t barW = std::max(80u, dstWidth / 5u);
    const uint32_t barH = std::max(4u, dstHeight / 120u);
    const uint32_t barX0 = (dstWidth - barW) / 2u;
    const uint32_t barX1 = barX0 + barW;
    const uint32_t barY0 = (dstHeight / 2u) - (barH / 2u);
    const uint32_t barY1 = barY0 + barH;

    const uint32_t trackX0 = (dstWidth > barW * 2u) ? (dstWidth - barW * 2u) / 2u : barX0;
    const uint32_t trackX1 = dstWidth - trackX0;
    const uint32_t border = 2u;

    if (dstFormat == OutputFormat::RGB32) {
        for (uint32_t y = 0; y < dstHeight; ++y) {
            uint8_t* row = dst + static_cast<size_t>(y) * dstWidth * 4u;
            const bool inBarY = (y >= barY0 && y < barY1);
            const bool topBotBorder = (y < border || y >= dstHeight - border);
            for (uint32_t x = 0; x < dstWidth; ++x) {
                const bool inBorder = topBotBorder || (x < border || x >= dstWidth - border);
                uint8_t r = kBgR, g = kBgG, b = kBgB;
                if (inBarY && x >= barX0 && x < barX1) {
                    r = kAcR; g = kAcG; b = kAcB;
                } else if ((inBarY && x >= trackX0 && x < trackX1) || inBorder) {
                    r = kTrR; g = kTrG; b = kTrB;
                }
                row[x * 4u + 0u] = b;
                row[x * 4u + 1u] = g;
                row[x * 4u + 2u] = r;
                row[x * 4u + 3u] = 0xFFu;
            }
        }
        return;
    }

    uint8_t bgY, bgU, bgV, acY, acU, acV, trY, trU, trV;
    rgb_to_yuv(kBgR, kBgG, kBgB, bgY, bgU, bgV);
    rgb_to_yuv(kAcR, kAcG, kAcB, acY, acU, acV);
    rgb_to_yuv(kTrR, kTrG, kTrB, trY, trU, trV);

    uint8_t* dstY = dst;
    uint8_t* dstUV = dst + static_cast<size_t>(dstWidth) * dstHeight;

    std::memset(dstY, bgY, static_cast<size_t>(dstWidth) * dstHeight);
    for (size_t i = 0; i < static_cast<size_t>(dstWidth) * (dstHeight / 2u); i += 2u) {
        dstUV[i] = bgU;
        dstUV[i + 1u] = bgV;
    }

    // Subtle hairline border (top/bottom + left/right)
    for (uint32_t y = 0; y < border && y < dstHeight; ++y) {
        std::memset(dstY + static_cast<size_t>(y) * dstWidth, trY, dstWidth);
        std::memset(dstY + static_cast<size_t>(dstHeight - 1u - y) * dstWidth, trY, dstWidth);
    }
    for (uint32_t y = 0; y < dstHeight; ++y) {
        uint8_t* row = dstY + static_cast<size_t>(y) * dstWidth;
        for (uint32_t x = 0; x < border && x < dstWidth; ++x) {
            row[x] = trY;
            row[dstWidth - 1u - x] = trY;
        }
    }

    // Track and centered indigo accent bar
    for (uint32_t y = barY0; y < barY1 && y < dstHeight; ++y) {
        uint8_t* yRow = dstY + static_cast<size_t>(y) * dstWidth;
        uint8_t* uvRow = dstUV + static_cast<size_t>(y / 2u) * dstWidth;
        for (uint32_t x = trackX0; x < trackX1 && x < dstWidth; ++x) {
            const bool isAccent = (x >= barX0 && x < barX1);
            yRow[x] = isAccent ? acY : trY;
            if ((x & 1u) == 0u) {
                uvRow[x] = isAccent ? acU : trU;
                uvRow[x + 1u] = isAccent ? acV : trV;
            }
        }
    }
}

bool SharedFrameReader::read_or_standby(
    uint8_t* dst,
    uint32_t dstBytes,
    uint32_t dstWidth,
    uint32_t dstHeight,
    OutputFormat dstFormat,
    int64_t nowUnixMs,
    int64_t* outTimestamp100ns) {
    const uint32_t requiredBytes = (dstFormat == OutputFormat::NV12)
        ? (dstWidth * dstHeight * 3u / 2u)
        : (dstWidth * dstHeight * 4u);
    if (!dst || dstBytes < requiredBytes || dstWidth < 2u || dstHeight < 2u) {
        return false;
    }

    if (ensure_mapped() && view_) {
        const auto* hdr = reinterpret_cast<const UnifyVCamHeader*>(view_);
        for (int attempt = 0; attempt < 2; ++attempt) {
            const uint64_t seq1 = std::atomic_ref<const uint64_t>(hdr->sequence).load(std::memory_order_acquire);
            const uint32_t magic = hdr->magic;
            const uint32_t version = hdr->version;
            const uint32_t width = hdr->width;
            const uint32_t height = hdr->height;
            const uint32_t stride = hdr->stride;
            const uint32_t format = hdr->format;
            const uint32_t slotCap = hdr->slot_capacity;
            const uint32_t activeSlot = hdr->active_slot;
            const int64_t updatedMs = hdr->updated_unix_ms;
            const int64_t timestamp100ns = hdr->timestamp_100ns;
            const uint32_t dataBytes = hdr->data_bytes;

            if (magic != UNIFY_VCAM_MAGIC || version != UNIFY_VCAM_VERSION || seq1 == 0) {
                break;
            }
            if ((nowUnixMs - updatedMs) > UNIFY_VCAM_STALE_MS) {
                break;
            }
            if (activeSlot > 1u || slotCap > UNIFY_VCAM_SLOT_BYTES || dataBytes == 0u || dataBytes > slotCap) {
                break;
            }
            if (width < 2u || height < 2u || width > UNIFY_VCAM_MAX_WIDTH || height > UNIFY_VCAM_MAX_HEIGHT) {
                break;
            }
            const size_t slotOffset = sizeof(UnifyVCamHeader) + static_cast<size_t>(activeSlot) * UNIFY_VCAM_SLOT_BYTES;
            if (slotOffset + dataBytes > UNIFY_VCAM_MAPPING_BYTES) {
                break;
            }

            const uint8_t* src = view_ + slotOffset;
            bool ok = false;
            if (format == UNIFY_VCAM_FMT_NV12) {
                const uint64_t needed = static_cast<uint64_t>(stride) * height * 3u / 2u;
                if (stride >= width && dataBytes >= needed) {
                    if (dstFormat == OutputFormat::NV12) {
                        copy_or_scale_nv12(src, width, height, stride, dst, dstWidth, dstHeight);
                    } else {
                        convert_nv12_to_rgb32(src, width, height, stride, dst, dstWidth, dstHeight);
                    }
                    ok = true;
                }
            } else if (format == UNIFY_VCAM_FMT_BGRA) {
                const uint64_t needed = static_cast<uint64_t>(stride) * height;
                if (stride >= width * 4u && dataBytes >= needed) {
                    if (dstFormat == OutputFormat::RGB32) {
                        copy_or_scale_bgra_to_rgb32(src, width, height, stride, dst, dstWidth, dstHeight);
                    } else {
                        convert_bgra_to_nv12(src, width, height, stride, dst, dstWidth, dstHeight);
                    }
                    ok = true;
                }
            }

            const uint64_t seq2 = std::atomic_ref<const uint64_t>(hdr->sequence).load(std::memory_order_acquire);
            if (ok && seq1 == seq2) {
                if (outTimestamp100ns) {
                    *outTimestamp100ns = timestamp100ns;
                }
                return true;
            }
        }
    }

    generate_standby(dst, dstWidth, dstHeight, dstFormat);
    if (outTimestamp100ns) {
        *outTimestamp100ns = 0;
    }
    return false;
}

} // namespace unify::camera
