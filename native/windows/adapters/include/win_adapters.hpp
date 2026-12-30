#pragma once
#include <cstdint>

namespace unify::win {

struct PowerStatus {
    bool valid;
    bool charging;
    uint8_t battery_percent;
};

PowerStatus query_power_status();
bool lock_current_workstation();

/// M14 authorized pointer movement via SendInput (unlocked normal desktop only).
bool send_relative_mouse_move(int32_t dx, int32_t dy);
bool send_mouse_click(bool right_button);
bool release_all_modifiers();

} // namespace unify::win
