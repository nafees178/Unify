cmake_minimum_required(VERSION 3.24)
project(unify_win_adapters LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# Native Win32/WinRT adapter layer (§3.2, §3.3).
# Runs strictly inside the interactive per-user session (never SYSTEM).
add_library(unify_win_adapters STATIC
    src/win_adapters.cpp
    src/clipboard_win.cpp
    src/fs_watcher.cpp
)
target_include_directories(unify_win_adapters PUBLIC include)
