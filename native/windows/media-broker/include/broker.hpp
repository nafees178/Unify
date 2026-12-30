#pragma once
#include <cstdint>

namespace unify::media {

struct BrokerCapabilities {
    bool d3d11_available;
    bool wgc_available;
    bool mf_virtual_camera_available;
    bool iddcx_driver_installed;
    uint32_t max_width;
    uint32_t max_height;
    uint32_t max_fps;
};

BrokerCapabilities probe_capabilities();

} // namespace unify::media
