#pragma once
#include <string>

namespace unify::win {

/// Read plain Unicode text from the Windows interactive user clipboard (M03).
/// Returns empty string if unavailable or non-text format.
std::string read_clipboard_text_utf8();

/// Write plain Unicode text to the Windows interactive user clipboard (M03).
bool write_clipboard_text_utf8(const std::string& text);

} // namespace unify::win
