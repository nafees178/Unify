#pragma once
#include <algorithm>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <vector>

namespace unify::audio {

/// Bounded PCM ring buffer for M11 virtual microphone (SysVAD user-mode bridge).
/// Emits silence immediately on underrun, mute, or session stop — never replays stale audio.
class PcmRingBuffer {
public:
    explicit PcmRingBuffer(size_t capacity_samples)
        : buffer_(capacity_samples, 0.0f), capacity_(capacity_samples) {}

    size_t write(const float* samples, size_t count) {
        size_t w = write_idx_.load(std::memory_order_relaxed);
        size_t r = read_idx_.load(std::memory_order_acquire);
        size_t free_space = capacity_ - ((w - r) % (capacity_ + 1));
        size_t to_write = std::min(count, free_space);
        for (size_t i = 0; i < to_write; ++i) {
            buffer_[(w + i) % capacity_] = samples[i];
        }
        write_idx_.store(w + to_write, std::memory_order_release);
        return to_write;
    }

    void read_or_silence(float* out, size_t count, bool muted) {
        if (muted) {
            std::fill_n(out, count, 0.0f);
            clear();
            return;
        }
        size_t r = read_idx_.load(std::memory_order_relaxed);
        size_t w = write_idx_.load(std::memory_order_acquire);
        size_t avail = w >= r ? (w - r) : 0;
        size_t to_read = std::min(count, avail);
        for (size_t i = 0; i < to_read; ++i) {
            out[i] = buffer_[(r + i) % capacity_];
        }
        if (to_read < count) {
            std::fill_n(out + to_read, count - to_read, 0.0f);
        }
        read_idx_.store(r + to_read, std::memory_order_release);
    }

    void clear() {
        read_idx_.store(write_idx_.load(std::memory_order_acquire), std::memory_order_release);
    }

private:
    std::vector<float> buffer_;
    size_t capacity_;
    std::atomic<size_t> read_idx_{0};
    std::atomic<size_t> write_idx_{0};
};

} // namespace unify::audio
