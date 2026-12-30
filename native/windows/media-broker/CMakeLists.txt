cmake_minimum_required(VERSION 3.24)
project(unify_media_broker LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# R4 skeleton for the optional C++20 native WebRTC / D3D11 / MF / WASAPI media broker (§3.2, §3.3).
# Actual libwebrtc linking and IddCx swapchain IPC are gated on SP01 and SP11 hardware spikes.
add_library(unify_media_broker STATIC
    src/broker_stub.cpp
)
target_include_directories(unify_media_broker PUBLIC include)
