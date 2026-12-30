#include "broker.hpp"

namespace unify::media {

BrokerCapabilities probe_capabilities() {
    // R4 baseline: no driver or hardware codec assumed until SP01/SP07/SP11 pass.
    return BrokerCapabilities{
        .d3d11_available = false,
        .wgc_available = false,
        .mf_virtual_camera_available = false,
        .iddcx_driver_installed = false,
        .max_width = 1280,
        .max_height = 720,
        .max_fps = 30,
    };
}

} // namespace unify::media
