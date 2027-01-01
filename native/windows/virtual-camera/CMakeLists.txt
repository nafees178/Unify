cmake_minimum_required(VERSION 3.24)
project(unify_vcam LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

add_library(unify_vcam SHARED
    src/dllmain.cpp
    src/frame_reader.cpp
    src/media_source.cpp
    src/virtual_camera.cpp
    unify_vcam.def
)

target_include_directories(unify_vcam PUBLIC include)
target_compile_definitions(unify_vcam PRIVATE
    UNICODE
    _UNICODE
    WIN32_LEAN_AND_MEAN
    NOMINMAX
    _WIN32_WINNT=0x0A00
    NTDDI_VERSION=0x0A00000B
)

if(MSVC)
    target_compile_options(unify_vcam PRIVATE /W4 /EHsc /permissive- /O2 /MT)
    target_link_options(unify_vcam PRIVATE /DEF:${CMAKE_CURRENT_SOURCE_DIR}/unify_vcam.def)
endif()

if(WIN32)
    target_link_libraries(unify_vcam PRIVATE
        mfplat
        mfuuid
        mf
        mfsensorgroup
        ole32
        advapi32
        shlwapi
    )
endif()
