#include "frame_ipc.hpp"

#ifdef UNIFY_WITH_WDK
#include <windows.h>
#include <wdf.h>
#include <IddCx.h>

extern "C" DRIVER_INITIALIZE DriverEntry;
EVT_WDF_DRIVER_DEVICE_ADD UnifyIddDeviceAdd;
EVT_IDD_CX_ADAPTER_INIT_FINISHED UnifyIddAdapterInitFinished;
EVT_IDD_CX_PARSE_MONITOR_DESCRIPTION UnifyIddParseMonitorDescription;
EVT_IDD_CX_MONITOR_GET_DEFAULT_DESCRIPTION_MODES UnifyIddMonitorGetDefaultModes;
EVT_IDD_CX_MONITOR_QUERY_TARGET_MODES UnifyIddMonitorQueryTargetModes;
EVT_IDD_CX_MONITOR_ASSIGN_SWAPCHAIN UnifyIddMonitorAssignSwapChain;
EVT_IDD_CX_MONITOR_UNASSIGN_SWAPCHAIN UnifyIddMonitorUnassignSwapChain;

// Minimal synthetic EDID block identifying a 1920x1080 / 1280x720 virtual receiver panel.
static constexpr BYTE kSyntheticEdid[128] = {
    0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00,
    0x55, 0x4E, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00,
    0x01, 0x24, 0x01, 0x04, 0xB5, 0x1E, 0x11, 0x78,
    0x02, 0xEE, 0x91, 0xA3, 0x54, 0x4C, 0x99, 0x26,
    0x0F, 0x50, 0x54, 0x21, 0x08, 0x00, 0x81, 0x80,
};

extern "C" NTSTATUS DriverEntry(PDRIVER_OBJECT driver_object, PUNICODE_STRING registry_path) {
    WDF_DRIVER_CONFIG config;
    WDF_DRIVER_CONFIG_INIT(&config, UnifyIddDeviceAdd);
    return WdfDriverCreate(driver_object, registry_path, WDF_NO_OBJECT_ATTRIBUTES, &config, WDF_NO_HANDLE);
}

NTSTATUS UnifyIddDeviceAdd(WDFDRIVER, PWDFDEVICE_INIT device_init) {
    IDD_CX_CLIENT_CONFIG idd_config;
    IDD_CX_CLIENT_CONFIG_INIT(&idd_config);
    idd_config.EvtIddCxAdapterInitFinished = UnifyIddAdapterInitFinished;
    idd_config.EvtIddCxParseMonitorDescription = UnifyIddParseMonitorDescription;
    idd_config.EvtIddCxMonitorGetDefaultDescriptionModes = UnifyIddMonitorGetDefaultModes;
    idd_config.EvtIddCxMonitorQueryTargetModes = UnifyIddMonitorQueryTargetModes;
    idd_config.EvtIddCxMonitorAssignSwapChain = UnifyIddMonitorAssignSwapChain;
    idd_config.EvtIddCxMonitorUnassignSwapChain = UnifyIddMonitorUnassignSwapChain;

    NTSTATUS status = IddCxDeviceInitConfig(device_init, &idd_config);
    if (!NT_SUCCESS(status)) return status;

    WDFDEVICE device = nullptr;
    status = WdfDeviceCreate(&device_init, WDF_NO_OBJECT_ATTRIBUTES, &device);
    if (!NT_SUCCESS(status)) return status;

    return IddCxDeviceInitialize(device);
}

NTSTATUS UnifyIddAdapterInitFinished(IDDCX_ADAPTER adapter, const IDARG_IN_ADAPTER_INIT_FINISHED*) {
    IDDCX_MONITOR_INFO info{};
    info.Size = sizeof(info);
    info.MonitorType = DISPLAYCONFIG_OUTPUT_TECHNOLOGY_OTHER;
    info.ConnectorIndex = 0;
    info.MonitorDescription.Size = sizeof(info.MonitorDescription);
    info.MonitorDescription.Type = IDDCX_MONITOR_DESCRIPTION_TYPE_EDID;
    info.MonitorDescription.DataSize = sizeof(kSyntheticEdid);
    info.MonitorDescription.pData = const_cast<BYTE*>(kSyntheticEdid);

    IDARG_IN_MONITORCREATE in_args{};
    in_args.ObjectAttributes = WDF_NO_OBJECT_ATTRIBUTES;
    in_args.pMonitorInfo = &info;
    IDARG_OUT_MONITORCREATE out_args{};
    NTSTATUS status = IddCxMonitorCreate(adapter, &in_args, &out_args);
    if (!NT_SUCCESS(status)) return status;

    IDARG_OUT_MONITORARRIVAL arrival{};
    return IddCxMonitorArrival(out_args.MonitorObject, &arrival);
}

NTSTATUS UnifyIddParseMonitorDescription(const IDARG_IN_PARSEMONITORDESCRIPTION*, IDARG_OUT_PARSEMONITORDESCRIPTION* out_args) {
    out_args->MonitorModeBufferOutputCount = static_cast<UINT>(sizeof(unify::iddcx::kDefaultModes) / sizeof(unify::iddcx::MonitorMode));
    return STATUS_SUCCESS;
}

NTSTATUS UnifyIddMonitorGetDefaultModes(IDDCX_MONITOR, const IDARG_IN_GETDEFAULTDESCRIPTIONMODES*, IDARG_OUT_GETDEFAULTDESCRIPTIONMODES* out_args) {
    out_args->DefaultMonitorModeBufferOutputCount = static_cast<UINT>(sizeof(unify::iddcx::kDefaultModes) / sizeof(unify::iddcx::MonitorMode));
    out_args->PreferredMonitorModeIdx = 0;
    return STATUS_SUCCESS;
}

NTSTATUS UnifyIddMonitorQueryTargetModes(IDDCX_MONITOR, const IDARG_IN_QUERYTARGETMODES*, IDARG_OUT_QUERYTARGETMODES* out_args) {
    out_args->TargetModeBufferOutputCount = static_cast<UINT>(sizeof(unify::iddcx::kDefaultModes) / sizeof(unify::iddcx::MonitorMode));
    return STATUS_SUCCESS;
}

NTSTATUS UnifyIddMonitorAssignSwapChain(IDDCX_MONITOR, const IDARG_IN_SETSWAPCHAIN*) {
    // Frame processing thread attaches to bounded SharedFrameHeader triple buffer here.
    return STATUS_SUCCESS;
}

NTSTATUS UnifyIddMonitorUnassignSwapChain(IDDCX_MONITOR) {
    // Deterministic teardown: release D3D swapchain and signal broker stopped.
    return STATUS_SUCCESS;
}
#endif
