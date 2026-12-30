#include "fs_watcher.hpp"

#ifdef _WIN32
#include <windows.h>
#endif

namespace unify::win {

bool wait_directory_change(const std::wstring& dir_path, uint32_t timeout_ms) {
#ifdef _WIN32
    HANDLE hChange = FindFirstChangeNotificationW(
        dir_path.c_str(),
        TRUE,
        FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE
    );
    if (hChange == INVALID_HANDLE_VALUE) {
        return false;
    }
    DWORD wait_res = WaitForSingleObject(hChange, timeout_ms);
    FindCloseChangeNotification(hChange);
    return wait_res == WAIT_OBJECT_0;
#else
    (void)dir_path;
    (void)timeout_ms;
    return false;
#endif
}

} // namespace unify::win
