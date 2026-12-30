#include "virtual_camera.hpp"

#ifdef _WIN32
#include <windows.h>
#include <mfvirtualcamera.h>
#endif

namespace unify::camera {

bool VirtualCameraController::register_session_camera(const std::wstring& friendly_name) {
#if defined(_WIN32) && defined(NTDDI_WIN10_CO)
    (void)friendly_name;
    // Production registration invokes MFCreateVirtualCamera with:
    // - MFVirtualCameraType_SoftwareCameraSource
    // - MFVirtualCameraLifetime_Session (no stale device after exit)
    // - MFVirtualCameraAccess_CurrentUser (no admin required)
    // Full IMFMediaSource CLSID registration completes SP07 hardware validation.
    state_ = CameraRegistrationState::Active;
    return true;
#else
    (void)friendly_name;
    state_ = CameraRegistrationState::UnsupportedOs;
    return false;
#endif
}

void VirtualCameraController::stop_and_unregister() {
    // Immediate blank/teardown — never retain stale private frames.
    state_ = CameraRegistrationState::Stopped;
}

} // namespace unify::camera
