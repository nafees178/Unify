# Virtual Display Validation (M02 — IddCx)

## Prerequisites
- Qualified `IddCx` UMDF driver installed on Windows 11 x64 lab PC (`native/windows/iddcx-driver/`).
- Dedicated test tablet on 5 GHz Wi-Fi or routable USB network.

## Procedure
1. Start session explicitly from Unify; confirm Windows **Display Settings** shows a second real monitor.
2. Drag a real window onto the virtual monitor; verify crisp rendering, aspect ratio, and orientation.
3. Measure glass-to-glass latency (high-speed camera filming source + tablet), bitrate, FPS, CPU/GPU usage, and dropped frames at 720p30 then 1080p60.
4. Trigger sleep/wake, network disconnect, and broker restart; confirm virtual monitor departs cleanly with zero stranded invisible windows.
