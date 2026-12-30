#pragma once
#include <algorithm>
#include <cstdint>

namespace unify::input {

#pragma pack(push, 1)
/// Standard Virtual HID Framework (VHF) gamepad report (M14-T04).
struct GamepadReport {
    uint16_t buttons;     // Bitmask of up to 16 buttons
    int16_t  left_x;      // [-32767, 32767]
    int16_t  left_y;
    int16_t  right_x;
    int16_t  right_y;
    uint8_t  left_trigger;
    uint8_t  right_trigger;
};
#pragma pack(pop)

inline GamepadReport neutral_report() {
    return GamepadReport{0, 0, 0, 0, 0, 0, 0};
}

} // namespace unify::input
