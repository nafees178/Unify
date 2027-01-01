#include "virtual_camera.hpp"
#include "virtual_camera_protocol.hpp"

namespace unify::camera {

bool VirtualCameraController::register_session_camera(const std::wstring& friendly_name) {
#if defined(_WIN32)
    const HRESULT hr = UnifyVCamStartSession(friendly_name.c_str());
    if (SUCCEEDED(hr)) {
        state_ = CameraRegistrationState::Active;
        return true;
    }
    state_ = CameraRegistrationState::Error;
    return false;
#else
    (void)friendly_name;
    state_ = CameraRegistrationState::UnsupportedOs;
    return false;
#endif
}

void VirtualCameraController::stop_and_unregister() {
#if defined(_WIN32)
    (void)UnifyVCamStopSession();
#endif
    state_ = CameraRegistrationState::Stopped;
}

} // namespace unify::camera
