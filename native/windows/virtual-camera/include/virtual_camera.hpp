#pragma once
#include <string>

namespace unify::camera {

enum class CameraRegistrationState {
    UnsupportedOs,
    Stopped,
    Active,
    Error,
};

class VirtualCameraController {
public:
    CameraRegistrationState state() const { return state_; }
    bool register_session_camera(const std::wstring& friendly_name);
    void stop_and_unregister();

private:
    CameraRegistrationState state_ = CameraRegistrationState::Stopped;
};

} // namespace unify::camera
