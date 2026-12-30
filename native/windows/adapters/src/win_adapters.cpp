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

bool send_relative_mouse_move(int32_t dx, int32_t dy) {
#ifdef _WIN32
    INPUT input{};
    input.type = INPUT_MOUSE;
    input.mi.dx = dx;
    input.mi.dy = dy;
    input.mi.dwFlags = MOUSEEVENTF_MOVE;
    return SendInput(1, &input, sizeof(INPUT)) == 1;
#else
    (void)dx;
    (void)dy;
    return false;
#endif
}

bool send_mouse_click(bool right_button) {
#ifdef _WIN32
    INPUT inputs[2]{};
    inputs[0].type = INPUT_MOUSE;
    inputs[0].mi.dwFlags = right_button ? MOUSEEVENTF_RIGHTDOWN : MOUSEEVENTF_LEFTDOWN;
    inputs[1].type = INPUT_MOUSE;
    inputs[1].mi.dwFlags = right_button ? MOUSEEVENTF_RIGHTUP : MOUSEEVENTF_LEFTUP;
    return SendInput(2, inputs, sizeof(INPUT)) == 2;
#else
    (void)right_button;
    return false;
#endif
}

bool release_all_modifiers() {
#ifdef _WIN32
    const WORD keys[] = { VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN };
    INPUT inputs[5]{};
    for (int i = 0; i < 5; ++i) {
        inputs[i].type = INPUT_KEYBOARD;
        inputs[i].ki.wVk = keys[i];
        inputs[i].ki.dwFlags = KEYEVENTF_KEYUP;
    }
    return SendInput(5, inputs, sizeof(INPUT)) == 5;
#else
    return false;
#endif
}

} // namespace unify::win
