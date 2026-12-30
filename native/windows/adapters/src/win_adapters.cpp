#include "win_adapters.hpp"

#ifdef _WIN32
#include <windows.h>
#endif

namespace unify::win {

PowerStatus query_power_status() {
#ifdef _WIN32
    SYSTEM_POWER_STATUS sps{};
    if (GetSystemPowerStatus(&sps) && sps.BatteryLifePercent <= 100) {
        return PowerStatus{
            .valid = true,
            .charging = (sps.ACLineStatus == 1),
            .battery_percent = sps.BatteryLifePercent,
        };
    }
#endif
    return PowerStatus{.valid = false, .charging = false, .battery_percent = 0};
}

bool lock_current_workstation() {
#ifdef _WIN32
    // M18 native lock only — never bypasses OS login or provides remote unlock.
    return LockWorkStation() != 0;
#else
    return false;
#endif
}

} // namespace unify::win
