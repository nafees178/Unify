#pragma once
#include <cstdint>

namespace unify::iddcx {

constexpr uint32_t kFrameMagic = 0x554E4946; // 'UNIF'
constexpr uint32_t kMaxFrameWidth = 3840;
constexpr uint32_t kMaxFrameHeight = 2160;
constexpr uint32_t kRingSlots = 3; // Triple-buffered bounded swapchain IPC (no unbounded queue)

enum class PixelFormat : uint32_t {
    Bgra8Unorm = 1,
    Nv12 = 2,
};

struct SharedFrameHeader {
    uint32_t magic;
    uint32_t sequence;
    uint32_t width;
    uint32_t height;
    uint32_t stride;
    uint32_t format;
    int64_t  timestamp_100ns;
    uint32_t dirty_rect_count;
};

struct MonitorMode {
    uint32_t width;
    uint32_t height;
    uint32_t refresh_hz;
};

constexpr MonitorMode kDefaultModes[] = {
    { 1280,  720, 30 },
    { 1280,  720, 60 },
    { 1920, 1080, 30 },
    { 1920, 1080, 60 },
};

} // namespace unify::iddcx
