#include "clipboard_win.hpp"

#ifdef _WIN32
#include <windows.h>
#endif

namespace unify::win {

std::string read_clipboard_text_utf8() {
#ifdef _WIN32
    if (!OpenClipboard(nullptr)) return {};
    std::string out;
    HANDLE hData = GetClipboardData(CF_UNICODETEXT);
    if (hData) {
        const wchar_t* wstr = static_cast<const wchar_t*>(GlobalLock(hData));
        if (wstr) {
            int len = WideCharToMultiByte(CP_UTF8, 0, wstr, -1, nullptr, 0, nullptr, nullptr);
            if (len > 1) {
                out.resize(static_cast<size_t>(len - 1));
                WideCharToMultiByte(CP_UTF8, 0, wstr, -1, out.data(), len, nullptr, nullptr);
            }
            GlobalUnlock(hData);
        }
    }
    CloseClipboard();
    return out;
#else
    return {};
#endif
}

bool write_clipboard_text_utf8(const std::string& text) {
#ifdef _WIN32
    int wlen = MultiByteToWideChar(CP_UTF8, 0, text.c_str(), -1, nullptr, 0);
    if (wlen <= 0) return false;
    HGLOBAL hMem = GlobalAlloc(GMEM_MOVEABLE, static_cast<size_t>(wlen) * sizeof(wchar_t));
    if (!hMem) return false;
    wchar_t* dst = static_cast<wchar_t*>(GlobalLock(hMem));
    if (!dst) {
        GlobalFree(hMem);
        return false;
    }
    MultiByteToWideChar(CP_UTF8, 0, text.c_str(), -1, dst, wlen);
    GlobalUnlock(hMem);

    if (!OpenClipboard(nullptr)) {
        GlobalFree(hMem);
        return false;
    }
    EmptyClipboard();
    HANDLE set_res = SetClipboardData(CF_UNICODETEXT, hMem);
    CloseClipboard();
    if (!set_res) {
        GlobalFree(hMem);
        return false;
    }
    return true;
#else
    (void)text;
    return false;
#endif
}

} // namespace unify::win
