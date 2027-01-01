#pragma once

#include <cstdint>
#include <windows.h>

namespace unify::camera {

enum class OutputFormat {
    NV12,
    RGB32,
};

/// Reads the latest frame from the shared-memory section produced by Unify Desktop,
/// falling back cleanly to a dark-graphite standby frame with an indigo accent bar.
class SharedFrameReader {
public:
    SharedFrameReader() = default;
    ~SharedFrameReader();

    SharedFrameReader(const SharedFrameReader&) = delete;
    SharedFrameReader& operator=(const SharedFrameReader&) = delete;

    /// Fills `dst` (size `dstBytes`) with either the latest fresh shared-memory frame
    /// or the standby frame. Never returns an uninitialized buffer.
    /// Returns true if a live producer frame was written, false if standby was generated.
    bool read_or_standby(
        uint8_t* dst,
        uint32_t dstBytes,
        uint32_t dstWidth,
        uint32_t dstHeight,
        OutputFormat dstFormat,
        int64_t nowUnixMs,
        int64_t* outTimestamp100ns);

    void close();

private:
    bool ensure_mapped();
    static void generate_standby(
        uint8_t* dst,
        uint32_t dstWidth,
        uint32_t dstHeight,
        OutputFormat dstFormat);

    HANDLE mapping_ = nullptr;
    const uint8_t* view_ = nullptr;
    int64_t last_open_attempt_ms_ = 0;
};

} // namespace unify::camera
