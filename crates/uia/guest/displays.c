// Disposable VM setup only. No changes in the adapter or on the Mac.
#define UNICODE
#include <windows.h>
#include <shellscalingapi.h>
#include <stdio.h>

typedef struct {
    MONITORINFOEXW primary, secondary;
    UINT first_dpi, second_dpi;
} Layout;

static BOOL CALLBACK show(HMONITOR monitor, HDC dc, LPRECT rect, LPARAM data) {
    (void)dc;
    Layout *layout = (Layout *)data;
    MONITORINFOEXW info = {0};
    info.cbSize = sizeof info;
    UINT x, y;
    if (!GetMonitorInfoW(monitor, (MONITORINFO *)&info) ||
        FAILED(GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &x, &y)) || x != y) return FALSE;
    printf("Display (%ld,%ld) %ldx%ld DPI=%u\n", rect->left, rect->top,
           rect->right - rect->left, rect->bottom - rect->top, x);
    if (info.dwFlags & MONITORINFOF_PRIMARY) {
        layout->primary = info;
        layout->first_dpi = x;
    } else {
        layout->secondary = info;
        layout->second_dpi = x;
    }
    return TRUE;
}

static BOOL read_layout(Layout *layout) {
    ZeroMemory(layout, sizeof *layout);
    return GetSystemMetrics(SM_CMONITORS) == 2 &&
           EnumDisplayMonitors(NULL, NULL, show, (LPARAM)layout) &&
           layout->first_dpi && layout->second_dpi;
}

// Settings uses these undocumented DisplayConfig requests for relative scaling.
// They are isolated to this pinned guest image. Fail closed on any mismatch.
static LONG scale_source(DISPLAYCONFIG_PATH_SOURCE_INFO source) {
    struct {
        DISPLAYCONFIG_DEVICE_INFO_HEADER header;
        INT32 lowest, current, highest;
    } range = {0};
    range.header.type = (DISPLAYCONFIG_DEVICE_INFO_TYPE)-3;
    range.header.size = sizeof range;
    range.header.adapterId = source.adapterId;
    range.header.id = source.id;
    LONG result = DisplayConfigGetDeviceInfo(&range.header);
    if (result != ERROR_SUCCESS) return result;
    printf("Scale steps %d %d %d\n", range.lowest, range.current, range.highest);
    if (range.lowest < -12 || range.lowest > 0 || range.lowest + 2 > range.highest)
        return ERROR_NOT_SUPPORTED;
    struct {
        DISPLAYCONFIG_DEVICE_INFO_HEADER header;
        INT32 step;
    } scale = {0};
    scale.header = range.header;
    scale.header.size = sizeof scale;
    scale.header.type = (DISPLAYCONFIG_DEVICE_INFO_TYPE)-4;
    scale.step = range.lowest + 2; // 100%, 125%, 150%
    return DisplayConfigSetDeviceInfo(&scale.header);
}

static LONG scale_secondary(LPCWSTR name) {
    DISPLAYCONFIG_PATH_INFO paths[2];
    DISPLAYCONFIG_MODE_INFO modes[12];
    UINT32 count = ARRAYSIZE(paths), mode_count = ARRAYSIZE(modes);
    LONG result = QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &count, paths, &mode_count, modes, NULL);
    if (result != ERROR_SUCCESS) return result;
    if (count != 2) return ERROR_NOT_SUPPORTED;
    for (UINT32 i = 0; i < count; ++i) {
        DISPLAYCONFIG_SOURCE_DEVICE_NAME entry = {0};
        entry.header.type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
        entry.header.size = sizeof entry;
        entry.header.adapterId = paths[i].sourceInfo.adapterId;
        entry.header.id = paths[i].sourceInfo.id;
        result = DisplayConfigGetDeviceInfo(&entry.header);
        if (result != ERROR_SUCCESS) return result;
        if (!wcscmp(name, entry.viewGdiDeviceName)) return scale_source(paths[i].sourceInfo);
    }
    return ERROR_NOT_FOUND;
}

int main(void) {
    WCHAR runner[32] = {0};
    DWORD n = GetEnvironmentVariableW(L"RUNNER_ENVIRONMENT", runner, ARRAYSIZE(runner));
    if (!n || n >= ARRAYSIZE(runner) || wcscmp(runner, L"github-hosted")) return 1;
    if (!SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)) return 2;
    Layout layout;
    if (!read_layout(&layout)) return 3;
    DEVMODEW mode = {0};
    mode.dmSize = sizeof mode;
    mode.dmFields = DM_POSITION | DM_PELSWIDTH | DM_PELSHEIGHT;
    mode.dmPelsWidth = 1920;
    mode.dmPelsHeight = 1080;
    mode.dmPosition.x = -1920;
    mode.dmPosition.y = 80;
    LONG result = ChangeDisplaySettingsExW(layout.secondary.szDevice, &mode, NULL, CDS_UPDATEREGISTRY, NULL);
    printf("Guest mode change %ld\n", result);
    if (result != DISP_CHANGE_SUCCESSFUL) return 4;
    Sleep(1500);
    if (!read_layout(&layout)) return 5;
    result = scale_secondary(layout.secondary.szDevice);
    printf("Guest scale change %ld\n", result);
    if (result != ERROR_SUCCESS) return 6;
    Sleep(1500);
    if (!read_layout(&layout) || layout.first_dpi != 96 || layout.second_dpi != 144 ||
        layout.secondary.rcMonitor.left != -1920 || layout.secondary.rcMonitor.top != 80) return 7;
    return 0;
}
