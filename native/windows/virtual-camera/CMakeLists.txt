cmake_minimum_required(VERSION 3.24)
project(unify_virtual_camera LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

add_library(unify_virtual_camera STATIC
    src/virtual_camera.cpp
)
target_include_directories(unify_virtual_camera PUBLIC include)
if(WIN32)
    target_link_libraries(unify_virtual_camera PUBLIC mfplat mf mfuuid)
endif()
