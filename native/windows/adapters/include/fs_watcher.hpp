#pragma once
#include <cstdint>
#include <string>

namespace unify::win {

/// Single-shot directory change check using Win32 FindFirstChangeNotificationW (M09).
/// Returns true if a file/directory change occurred within `timeout_ms`.
/// Events are strictly hints — reconciliation always verifies hashes/manifests.
bool wait_directory_change(const std::wstring& dir_path, uint32_t timeout_ms);

} // namespace unify::win
