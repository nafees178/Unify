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

} // namespace unify::win
